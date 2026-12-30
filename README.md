<p align="center">
    <img src="assets/icon.png" width="220px" alt="Speech Translate Logo">
</p>

<h1 align="center">Speech Translate</h1>

<p align="center">
    <a href="https://github.com/Dadangdut33/Speech-Translate/issues"><img alt="GitHub issues" src="https://img.shields.io/github/issues/Dadangdut33/Speech-Translate"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/pulls"><img alt="GitHub pull requests" src="https://img.shields.io/github/issues-pr/Dadangdut33/Speech-Translate"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/releases/latest"><img alt="GitHub downloads" src="https://img.shields.io/github/downloads/Dadangdut33/Speech-Translate/total?label=downloads%20(github)"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/releases/latest"><img alt="GitHub release (latest SemVer)" src="https://img.shields.io/github/v/release/Dadangdut33/Speech-Translate"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/commits"><img alt="GitHub commits since latest release (by date)" src="https://img.shields.io/github/commits-since/Dadangdut33/Speech-Translate/latest"></a><br>
    <a href="https://github.com/Dadangdut33/Speech-Translate/stargazers"><img alt="GitHub Repo stars" src="https://img.shields.io/github/stars/Dadangdut33/Speech-Translate?style=social"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/network/members"><img alt="GitHub forks" src="https://img.shields.io/github/forks/Dadangdut33/Speech-Translate?style=social"></a>
</p>

Speech Translate is a native, cross-platform desktop application written in **Rust** and **GPUI** for real-time speech transcription, translation, speaker diarization, live dictation, Speech-to-Speech (TTS), batch media processing, and multi-track subtitle editing. It uses a Windows 11 Fluent Design interface (Dark and Light themes) using GPUI with looks inspired by PyQt-Fluent-Widgets.

Speech Translate brings together local and cloud speech engines (`whisper.cpp`, Sherpa ONNX, Trit, Kyutai STT, Qwen3-ASR, and OpenAI-compatible APIs) with free web translation services, DeepL official API, local argos Translate, local NMT ONNX, LibreTranslate, and LLM/API compatible translation services inside one standalone binary suite.

The main vision of the app is to provide these simple things:

1. Live transcription
2. Live translation
3. Live dictation
4. Speech-to-Speech (TTS)
5. Batch media transcription and or translation with a simple subtitle editor

<p align="center">
  <img src="preview/1.png" width="700" alt="Speech Translate Transcribe Window">
</p>

<details>
  <summary>Preview - Usage</summary>
  <p align="center">
    <video src="https://private-user-images.githubusercontent.com/57717531/762636936-6a4d8fcb-efcd-477b-ada1-034b8e46768f.mp4?jwt=eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJpc3MiOiJnaXRodWIuY29tIiwiYXVkIjoicmF3LmdpdGh1YnVzZXJjb250ZW50LmNvbSIsImtleSI6ImtleTUiLCJleHAiOjE3OTg0NzkyNDUsIm5iZiI6MTc5ODQ3ODk0NSwicGF0aCI6Ii81NzcxNzUzMS83NjI2MzY5MzYtNmE0ZDhmY2ItZWZjZC00NzdiLWFkYTEtMDM0YjhlNDY3NjhmLm1wND9YLUFtei1BbGdvcml0aG09QVdTNC1ITUFDLVNIQTI1NiZYLUFtei1DcmVkZW50aWFsPUFLSUFWQ09EWUxTQTUzUFFLNFpBJTJGMjAyNjEyMjglMkZ1cy1lYXN0LTElMkZzMyUyRmF3czRfcmVxdWVzdCZYLUFtei1EYXRlPTIwMjYxMjI4VDE3MjkwNVomWC1BbXotRXhwaXJlcz0zMDAmWC1BbXotU2lnbmF0dXJlPWNjOTk5MDkzNmFmMzBhYjBmMmM5ZTI0ZTc4MTY2Yzg5MjM3N2QxNmYxNWE2YjlmOTBkOTJkNWY2OTQ1OWJmZGEmWC1BbXotU2lnbmVkSGVhZGVycz1ob3N0JnJlc3BvbnNlLWNvbnRlbnQtdHlwZT12aWRlbyUyRm1wNCJ9.YV7BNG8UY3mJF_vW0gfQkv_uW8uUns11CKi6NdIOyDU" width="700"></video><br />
    New Dictation Feature<br /><br />
    <img src="preview/quick-control.png" width="700" alt="quick control"><br />
    A small floating quick control window that can help when main window is minimized<br /><br />
    <img src="preview/live-capture.png" width="700" alt="live preview"><br />
    Live preview of the transcription feature with separate result window and speaker diarization enabled<br /><br />
    <img src="preview/capture-window.png" width="700" alt="live preview"><br />
    Live preview of the transcription feature with separate result window and speaker diarization enabled<br /><br />
    <img src="preview/s2s.png" width="700" alt="Speech-to-Speech and TTS"><br />
    Speech-to-Speech &amp; TTS routing and voice test<br /><br />
    <img src="preview/batch.png" width="700" alt="Media Hub and Batch Process"><br />
    Media Hub &amp; Batch Process<br /><br />
    <img src="preview/tools.png" width="700" alt="Window Tools and Subtitle Overlays"><br />
    Window Tools<br /><br />
    <img src="preview/video-editor-example.png" width="700" alt="video-editor-example"><br />
    Video editor example (this is taken from history, hence why no video preview is shown)
  </p>
</details>

<details>
  <summary>Preview - Settings and supported languages</summary>
  <p align="center">
    <img src="preview/settings-asr.png" width="700" alt="Settings - STT / ASR Runtime and Compute Device"><br />
    STT / ASR — unified Runtime &amp; Compute Device chooser with hardware detection<br /><br />
    <img src="preview/settings-asr-models.png" width="700" alt="Settings - Model Table and Language Inspector"><br />
    Model table with Languages column and upstream language refresh<br /><br />
    <img src="preview/mms-languages.png" width="800" alt="MMS word alignment language list with a search field for names and codes"><br />
    Search the MMS language list before downloading the alignment helper.<br /><br />
    <img src="preview/settings-tts.png" width="700" alt="Settings - TTS / S2S"><br />
    TTS / S2S — engine voice settings directly above the unified Voice Preview<br /><br />
    <img src="preview/settings-backup.png" width="700" alt="Settings - Backup and Import"><br />
    Backup &amp; Import — selective JSON export/restore and SQLite database integrity<br /><br />
    <img src="preview/recommendations-live.png" width="800" alt="Live capture recommendations with CPU and GPU choices, runtime readiness and memory budgets"><br />
    Helper for choosing models / recommendations.
  </p>
</details>

<br />

<h1>Table Of Contents</h1>

- [🚀 Features](#-features)
- [📜 Requirements](#-requirements)
- [🔧 Installation](#-installation)
  - [From Prebuilt Release / Installer](#from-prebuilt-release--installer)
  - [With pipx or uvx (Release Wheels)](#with-pipx-or-uvx-release-wheels)
    - [What happens when you install with `pipx` or `uvx`](#what-happens-when-you-install-with-pipx-or-uvx)
  - [Install from Git with Cargo](#install-from-git-with-cargo)
  - [From Git (Development)](#from-git-development)
  - [Preparing a Release](#preparing-a-release)
- [📚 More Information](#-more-information)
- [🛠️ Development](#️-development)
  - [Workspace Structure](#workspace-structure)
  - [Setup](#setup)
  - [Running the App](#running-the-app)
  - [Development checks](#development-checks)
  - [Local build guide](#local-build-guide)
    - [Portable packages and Windows installer](#portable-packages-and-windows-installer)
    - [Bundle media tools and build a wheel](#bundle-media-tools-and-build-a-wheel)
    - [Test a local package](#test-a-local-package)
  - [Compatibility](#compatibility)
- [💡 Contributing](#-contributing)
- [License](#license)
- [Attribution](#attribution)
- [Other](#other)

# 🚀 Features

- **Real-time capture (Mic, Speaker, or Both)** 🎙️ — Capture microphone input, system audio loopback, or mix both into one transcript. Choose devices directly on the Transcribe page (use headphones when capturing both to avoid echo). On Linux and macOS, pick a monitor or virtual loopback device. Optional confirmation before starting live transcription is enabled by default in **Settings → General**.
- **Multi-engine local & cloud STT / ASR** — Manage named profiles (`profiles.json`), resume interrupted downloads and verify SHA-256 when the model includes a checksum, inspect compatible languages, refresh Hugging Face listings with local caching, filter by scope (`Recommended`, `All`, `Installed`, `Custom`) and language, or register custom exports:
  - **`whisper.cpp` (GGML)**: Tiny → Large-v3-Turbo, Distil-Large-v3, and Q4/Q5/Q8 quantized models (CPU / CUDA / Vulkan / Metal).
  - **Sherpa ONNX**: Offline [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx/releases) packs for Parakeet TDT (v2 & v3), Canary Flash, SenseVoice, Moonshine, Zipformer, NeMo CTC, and Paraformer (CPU, CUDA 12/13 on Windows & Linux x64, Core ML on macOS; DirectML and OpenVINO GPU via importing a compatible build).
    - For live and batch recognition, the bundled worker reuses the model across segments with Sherpa 2.0.4 CPU and CUDA libraries, including the shared ONNX Runtime options. Other decoder versions and CLI-only packs use the per-segment command. Enable model warming to load the recognizer before capture. For small INT8 models, try CPU as well as GPU and compare the inference times shown during capture.
  - **[Trit](runtimes/README.md#trit-and-qwen-asr-cli) & Qwen3-ASR**: Upstream CPU/GPU binaries (explicit `CPU` or `GPU` selection) with Qwen3-ASR 0.6B/1.7B weights and an optional Linux/macOS CPU-only Qwen ASR CLI tab.
  - **[Kyutai STT](runtimes/README.md#kyutai-stt)**: Bundled CPU workers with optional CUDA 12 download (Windows/Linux x64) or Metal (Apple Silicon) for English and English/French checkpoints.
  - **Cloud & Self-hosted**: Groq, OpenAI, and custom servers implementing the OpenAI audio transcription API.
  - **[Optional speech helpers](docs/SPEECH_HELPERS.md)** — Add Silero speech detection, English or multilingual word timing with Wav2Vec2 or MMS, or Pyannote speaker turn detection to individual whisper.cpp and Sherpa ONNX profiles. Built-in processing works without these downloads. Under **Optional speech helpers → MMS · Multilingual**, choose **View 129 languages** to search the bundled list by name or code. This list describes word alignment. Your transcription model still determines which speech it can recognize.
  - Manage per-profile hallucination and repetition filters in **Settings → Filters → Profiles**.
- **Flexible translation** — Free web providers, DeepL (Free/Pro with quota display), Yandex, LibreTranslate, MyMemory, OpenAI-compatible LLMs (OpenAI, Gemini, Claude, Ollama, OpenRouter), and [offline ONNX NMT and Argos Translate](runtimes/README.md#offline-translation).
- **Fast local translation** — For live captions translations, try [Argos Translate](runtimes/README.md#argos-translate). Install the language pair once and translate locally on CPU without waiting for a web service.
- **Speech-to-Speech & TTS** — Route finalized transcripts or translations to speakers or a virtual microphone, with Pocket TTS (local CPU with INT8 option), system voices, and a unified **Voice Preview** card anchored at the bottom directly beneath each tab's voice settings (stays disabled until the chosen engine is ready).
- **Live Dictate** — Send completed transcript or translation segments to the focused text field or clipboard (`Arm Dictate` on Transcribe; focus is checked before and after recognition, and pausing or stopping disarms automatically). Use Copy on Wayland; X11 typing uses `xdotool`; macOS requires Accessibility and System Events access.
- **Floating Subtitle Overlays** — Combined, Separate, Original-only, or Translation-only transparent windows with per-window opacity, tint, pin, lock, click-through, and toolbar controls.
- **Media Hub & Batch Process** 📂 — Drop audio or video files to manage titles, tags, languages, tasks, and output formats per file. Duplicate detection flags identical files even after a rename or move. Expand **Batch log** to follow audio processing, recognition, translation, and exports. Pause auto-scroll to inspect a step or copy the latest 300 events.
- **Standalone Subtitle Editor & Hub** — Browse projects in the Editor Hub with search, filter, sort, and pagination before editing multiple synchronized subtitle tracks with a silent video preview (`F11` fullscreen, right-click or gear for quality/fps/opacity), waveform timeline, edge dragging, and cue timing shortcuts (`Space` play/pause, `S` stop, `Left`/`Right` ±100 ms, `Shift`+Arrow jump cue, `I`/`O` set in/out, `Ctrl`/`Cmd`+wheel/`+`/`-`/`0` zoom). Export SRT, VTT, ASS, LRC, TXT, CSV, TSV, or multi-track JSON.
  - **Timing tools → Regroup subtitles** lets you split long cues or join short ones on the active track without transcribing again. Set a word limit and target duration, then preview and apply. Locked cues stay intact. Review estimated timings and proportional translation splits. One undo restores the previous grouping.
- **Backup & Import** — Selectively export and restore portable JSON configuration backups across 8 Settings-aligned categories (API keys and credentials excluded by default) and run SQLite database integrity checks in **Settings → Backup & Import**.
- **Hardware Telemetry, Hotkeys, IPC & `stctl` CLI** — Live GPU/VRAM/compute status pill, global shortcuts, JSON-RPC local socket IPC, `stctl` automation CLI, and an optional OBS Browser Source caption bridge.

# 📜 Requirements

- Supported Operating Systems:

| OS | Prebuilt Release / Archive | `pipx` / `uvx` Wheel | From Git (Cargo) |
| :-: | :-: | :-: | :-: |
| Windows 10/11 (x64) | ✔️ | ✔️ | ✔️ |
| Linux (x64, glibc) | ✔️ | ✔️ | ✔️ |
| macOS 14+ (Apple Silicon) | ✔️ | ✔️ | ✔️ |

Python is optional for the desktop app. The `pipx` / `uvx` launcher requires Python 3.9+. The [local packaging scripts](#local-build-guide) require Python 3.11+.

- **System audio loopback:** Native WASAPI loopback on Windows, PipeWire/PulseAudio `.monitor` sources on Linux, and CoreAudio/virtual loopback (e.g., [BlackHole](https://github.com/ExistentialAudio/BlackHole)) on macOS.
- **Media tools (video preview, thumbnails, audio streams)** — Official releases include `ffmpeg` and `ffprobe`. For a source build, put both on `PATH` or [bundle them beside the app](#bundle-media-tools-and-build-a-wheel).
- **Internet connection:** Only needed for downloading runtimes/models, refreshing Hugging Face listings or upstream language catalogs, and calling cloud/web engines.
- **GPU acceleration (optional):** Managed CUDA runtime packs (whisper.cpp, Sherpa ONNX CUDA 12/13, Kyutai CUDA 12) require a compatible NVIDIA driver; Sherpa ONNX CUDA additionally expects separately installed CUDA runtime, cuBLAS, cuFFT, and cuDNN 9 libraries. DirectML (Windows) and OpenVINO GPU (Windows/Linux x64) require importing a compatible `sherpa-onnx` build because upstream `k2-fsa/sherpa-onnx` releases only ship CPU/Core ML and CUDA binaries. Apple Silicon uses Metal / Core ML where supported.

Typical `whisper.cpp` GGML model footprints (quantized Q5/Q8 variants use substantially less VRAM/RAM):

| Size | Parameters | Approx. VRAM (FP16) | Relative speed |
| :-: | :-: | :-: | :-: |
| tiny | 39 M | ~1 GB | ~32x |
| base | 74 M | ~1 GB | ~16x |
| small | 244 M | ~2 GB | ~6x |
| medium | 769 M | ~5 GB | ~2x |
| large | 1550 M | ~10 GB | 1x |

The app have other runtime besides `whisper.cpp` that can run on CPU or GPU, including Sherpa ONNX, Trit, Kyutai STT, and Qwen3-ASR. See [local runtime setup](runtimes/README.md) for engine-specific GPU notes.

# 🔧 Installation

> [!IMPORTANT]
> Check the [Requirements](#-requirements) above and [local runtime setup](runtimes/README.md) for engine-specific GPU notes.

## From Prebuilt Release / Installer

These instructions apply to v2 packages. If the latest release is still 1.x, use the [v2 source build](#install-from-git-with-cargo) or select a v2 prerelease from the [release list](https://github.com/Dadangdut33/Speech-Translate/releases).

1. Download the [latest published release](https://github.com/Dadangdut33/Speech-Translate/releases/latest).
   - **Windows x64:** Use the setup executable for in-app upgrades, or extract the portable archive.
   - **Linux x64 / macOS Apple Silicon:** Extract the portable archive and keep `speech-translate`, `stctl`, `st-worker`, and `media-tools` together.
2. Launch `speech-translate`.
3. Follow the onboarding wizard to choose a speech engine, download a model, and select a voice for TTS/S2S. You can change these later in **Settings → STT / ASR** and **Settings → TTS / S2S**.
4. Try out the app! make sure to install the proper runtime and model for your chosen engine. See [local runtime setup](runtimes/README.md) for details.

## With pipx or uvx (Release Wheels)

Each v2 release publishes platform wheels that wrap the native binary suite with no Rust compiler or separate FFmpeg install required (Python 3.9+ needed only for the launcher):

| System | Wheel suffix |
| --- | --- |
| Windows x64 | `win_amd64.whl` |
| Linux x64 (glibc) | `linux_x86_64.whl` |
| macOS 14+ (Apple Silicon) | `macosx_14_0_arm64.whl` |

Replace `WHEEL_URL_OR_PATH` with the wheel URL from [GitHub Releases](https://github.com/Dadangdut33/Speech-Translate/releases) or a downloaded local wheel path:

```sh
# Install once with pipx
pipx install "WHEEL_URL_OR_PATH"
speech-translate
stctl status

# Or run on demand with uvx
uvx --from "WHEEL_URL_OR_PATH" speech-translate

# Persistent uv installation
uv tool install "WHEEL_URL_OR_PATH"
```

To update, close the app and re-run the install command with `--force` and the new wheel.

### What happens when you install with `pipx` or `uvx`

- **It is a native binary wrapper, not a Python ML stack.** The wheel (`py3-none-{platform}`, `Root-Is-Purelib: false`) packages the prebuilt `speech-translate`, `stctl`, `st-worker`, `st-kyutai` (plus `st-kyutai-cuda` on Windows/Linux x64), bundled `media-tools/ffmpeg` & `media-tools/ffprobe`, `assets/changelog.txt`, and a 22-line Python launcher (`packaging/python/launcher.py`). No PyTorch, Whisper Python packages, or Rust compiler are installed.
- **How commands launch:** `pipx` and `uv` create `speech-translate` and `stctl` console scripts that invoke the native binary directly beside its bundled worker and FFmpeg tools (`os.execv` on Linux/macOS, `subprocess.call` on Windows).
- **`pipx install` vs `uv tool install` vs `uvx`:**
  - `pipx install` / `uv tool install` keep the native bundle in an isolated tool environment and put `speech-translate` and `stctl` on your `PATH`.
  - `uvx --from ... speech-translate` unpacks the wheel into `uv`'s cache and runs it without permanently installing CLI shims on your `PATH`.
- **Your settings and models are not wiped on upgrade or `uvx` cache cleanup.** All configuration, SQLite history/projects, downloaded models, and managed runtimes live in your user `{base_dir}` (configurable in Settings), outside the Python tool environment.
- **First launch still needs a speech backend:** Like the portable archive, you choose and install a runtime pack (e.g., `whisper.cpp`, `Sherpa ONNX`, `Trit`, or `Kyutai`) and download a model — or configure a Cloud API endpoint — during onboarding or in **Settings → STT / ASR**.

## Install from Git with Cargo

Install stable Rust and the [platform build dependencies](#setup), then run the following commands.

```sh
cargo install --locked --git https://github.com/Dadangdut33/Speech-Translate.git st-app st-cli st-worker
speech-translate
```

Cargo installs `speech-translate`, `stctl`, and `st-worker`. To use Kyutai, [build its workers](runtimes/README.md#building-kyutai-from-source) and copy them beside the installed `speech-translate` executable.

To pin a release, add `--tag v2.0.0` (or another published tag) before `st-app`. Make sure `ffmpeg` and `ffprobe` are on `PATH` for video preview, thumbnails, and audio stream selection. Uninstall with `cargo uninstall st-app st-cli st-worker`.

## From Git (Development)

Follow [Setup](#setup) to clone the repository and [run the app](#running-the-app). To try an installer or portable build before publishing, follow the [local build guide](#local-build-guide).

## Preparing a Release

Run the [development checks](#development-checks) and [test a local package](#test-a-local-package) before tagging.

1. Add a section at the top of [assets/changelog.txt](assets/changelog.txt) with a heading such as `[V2.0.0 Summary]` and one dash-prefixed bullet per user-visible change. Keep `Cargo.toml` workspace version and `Cargo.lock` aligned with the tag.
2. Push the matching tag (e.g., `v2.0.0`). The [release workflow](.github/workflows/release.yml) builds the Windows installer, portable archives, and platform wheels.
3. Review the generated draft before publishing. [scripts/generate_release_notes.py](scripts/generate_release_notes.py) pulls the matching changelog section, adds a comparison link, install commands, download sizes, and SHA-256 checksums.

# 📚 More Information

- [Architecture & code structure](docs/ARCHITECTURE.md) — workspace layering, React-to-GPUI guide, and module map.
- [Local speech runtimes guide](runtimes/README.md) — `whisper.cpp`, Kyutai STT, Trit, Qwen ASR CLI, imports, and source builds.
- [Changelog](assets/changelog.txt) — release history (also bundled inside **About** for offline viewing).
- [Project Wiki](https://github.com/Dadangdut33/Speech-Translate/wiki) — additional usage notes and background documentation.

# 🛠️ Development

Start with [Setup](#setup) for a fresh checkout. See the [architecture guide](docs/ARCHITECTURE.md) for the module map and UI conventions.

## Workspace Structure

```text
crates/
├── st-core       # Domain model, SQLite storage, Backup/Import, profiles, language cache, subtitles I/O
├── st-models     # Curated + HF model discovery, resumable SHA-256 downloader, runtime packs, telemetry
├── st-audio      # CPAL mic & loopback capture, 512-sample VAD, Symphonia/OPUS decoding, playback
├── st-asr        # whisper.cpp, Sherpa ONNX (7 families), Trit/Qwen/Kyutai, Cloud ASR, diarization
├── st-translate  # Free web translators, DeepL, Yandex, LibreTranslate, LLM, offline ONNX NMT, and Argos Translate
├── st-tts        # Kokoro, Piper, Pocket TTS, system voices, TTS routing, and voice previews
├── st-ipc        # Local socket JSON-RPC IPC server/client and OBS Browser Source caption bridge
├── st-hotkeys    # Cross-platform global shortcuts with IPC fallback
├── st-ui         # GPUI Fluent Design UI, Settings, overlays, Media Hub, and Subtitle Editor
├── st-app        # Desktop entry point (`speech-translate`) and system tray integration
├── st-cli        # Companion IPC CLI (`stctl`)
└── st-worker     # Isolated inference worker process (`st-worker`)
```

## Setup

Start with Git and [stable Rust via rustup](https://rustup.rs/). If you already build Rust desktop apps, you can [try the Cargo build](#running-the-app) after cloning. The default build needs native tools for bundled SQLite and the desktop UI. You can skip Python, the CUDA Toolkit, and the [packaging tools](#local-build-guide) for this build.

- **Windows 10/11 x64** — The default MSVC toolchain uses the C++ build tools and Windows SDK. [Rustup can offer to install them](https://rust-lang.github.io/rustup/installation/windows-msvc.html) during setup. If `link.exe`, `rc.exe`, or `fxc.exe` is missing, check **Desktop development with C++** and the Windows SDK in Visual Studio Installer.
- **macOS 14+** — GPUI compiles Metal shaders. Use Xcode with the Metal toolchain available to `xcrun`. For an Apple Silicon release build, set `export MACOSX_DEPLOYMENT_TARGET=14.0`.
- **Linux x64** — Install a C compiler, `pkg-config`, and development libraries for audio, the desktop UI, and the system tray, including ALSA and GTK 3. Package names vary by distribution.

<details>
<summary>Ubuntu 24.04 packages used by the release workflow</summary>

This list includes tools for packaging and optional components. See the [release workflow](.github/workflows/release.yml) for the full build sequence.

```sh
sudo apt-get update
sudo apt-get install -y \
  pkg-config cmake nasm build-essential libclang-dev \
  libasound2-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig1-dev \
  libvulkan-dev glslc libgtk-3-dev libayatana-appindicator3-dev libxdo-dev
```

</details>

Clone the repository and run the remaining commands from its root.

```sh
git clone https://github.com/Dadangdut33/Speech-Translate.git
cd Speech-Translate
rustup component add rustfmt clippy
```

## Running the App

Build all three binaries once so the desktop app can find its worker in `target/debug/`. On subsequent runs, Cargo recompiles changes to the app and its dependencies. Repeat the build command after editing the worker or CLI.

```sh
cargo build --locked -p st-app -p st-cli -p st-worker
cargo run --locked -p st-app
```

Quit any existing instance, including the tray icon, before switching builds. Otherwise the new process may just activate the running app. On first launch, choose a speech engine and install its runtime and model in onboarding or **Settings → STT / ASR**. See the [runtime guide](runtimes/README.md) for engine-specific steps.

Use the status bar to open **App log** or **Setup log**. On Windows, enable **Settings → Logging → Show Windows console** and restart if you prefer a separate console.

With the desktop app running, try the CLI in a second terminal.

```sh
cargo run --locked -p st-cli -- status
cargo run --locked -p st-cli -- profile list
cargo run --locked -p st-cli -- model list
```

**Optional Kyutai support** requires a separate worker build. Install the [packaging prerequisites](#local-build-guide) and run `python scripts/build_local.py dev-kyutai` to put the workers in `target/debug/`. Append `--release` for `target/release/` or `--cpu-only` to skip CUDA.

## Development checks

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets

# Fast headless UI checks
cargo test --locked -p st-ui --test ui_smoke_all_pages --test text_input_behavior

# Full Rust suite and packaging script tests
cargo test --locked --workspace
python -B -m unittest discover -s scripts
```

<a id="building"></a>

## Local build guide

For **optimized binaries only**, use Cargo. This writes `speech-translate`, `stctl`, and `st-worker` to `target/release/` (`.exe` on Windows). Kyutai, media tools, and installers are separate.

```sh
cargo build --locked --release -p st-app -p st-cli -p st-worker
```

For **local packages**, use [scripts/build_local.py](scripts/build_local.py) on the target OS. It builds the app and Kyutai workers, then copies the binaries, assets, and licenses into `dist/`. It does not create a Git tag or publish anything.

- Complete [Setup](#setup). The packaging script uses Python 3.11+ and builds Kyutai even with `--cpu-only`. For that worker, install CMake and a C++ compiler, plus Ninja on Windows. Use `python3` wherever `python` points to an older interpreter or is unavailable.
- Use Cargo's default `target/` directory. The script looks for binaries in `target/release/`.
- Windows and Linux x64 builds include CPU and CUDA workers by default. If CUDA 12.6 is missing, the first build downloads about 750 MB of verified build tools. Add `--cpu-only` to skip Kyutai CUDA. Apple Silicon uses Metal.
- Model weights are downloaded separately. To enable Kyutai GPU inference on Windows or Linux, select **Install CUDA and use GPU** in **Settings → STT / ASR → Kyutai**. This installs the [runtime libraries](runtimes/README.md#kyutai-stt) on the machine running the app.

### Portable packages and Windows installer

**Windows x64** — Run in Developer PowerShell. Omit the first command if Inno Setup is installed. For a portable ZIP alone, skip Inno Setup and omit `--installer`.

```powershell
winget install JRSoftware.InnoSetup
python scripts/build_local.py release --locked --zip --installer
```

**Linux x64 or macOS Apple Silicon** — The same `--zip` flag creates a compressed tar archive on these platforms.

```sh
python3 scripts/build_local.py release --locked --zip
```

| Platform | Portable folder under `dist/` | Additional outputs under `dist/` |
| --- | --- | --- |
| Windows x64 | `speech-translate-windows-x64/` | `speech-translate-windows-x64.zip`, `speech-translate-windows-x64-setup.exe` |
| Linux x64 | `speech-translate-linux-x64/` | `speech-translate-linux-x64.tar.gz` |
| macOS Apple Silicon | `speech-translate-macos-arm64/` | `speech-translate-macos-arm64.tar.gz` |

Use `python scripts/build_local.py release --locked` for just the portable folder. Add `--skip-cargo` to reuse existing release binaries when repackaging. The script still builds the Kyutai workers. Use `--clean` to clear the platform's portable folder before staging, including any previously bundled media tools.

### Bundle media tools and build a wheel

**Only need the app, ZIP, or Windows installer?** Use the [portable package commands](#portable-packages-and-windows-installer). Add `--media-tools` to bundle FFmpeg and FFprobe for machines that lack them on `PATH`. Use `--wheel` when you also want a `.whl` for `pipx` or `uvx`.

The first wheel build can take several minutes while it prepares FFmpeg and FFprobe. Later builds reuse them.

- **Python dependencies** — The script uses `wheel==0.48.0` and `packaging>=24` from the active Python environment when available. Otherwise it creates `target/wheel-venv/` and installs them there with pip. The first setup needs Python's `venv` support and access to the packages. No manual activation or global install is needed.
- **Media tools** — The script reuses `ffmpeg` and `ffprobe` in the portable folder's `media-tools/` directory. If either is missing, it builds both from the pinned FFmpeg source. The wheel needs its own copies even when both commands are on `PATH`. Use `--media-tools` to force a rebuild.
- **Kyutai** — Windows and Linux x64 wheels include the CUDA worker. Omit `--cpu-only` on these platforms.

**Windows** — For the first media build, install [MSYS2](https://www.msys2.org/) and run this once in its **UCRT64** shell.

```sh
pacman -S --needed make tar xz curl diffutils mingw-w64-ucrt-x86_64-gcc mingw-w64-ucrt-x86_64-nasm
```

Run the build from the repository root in PowerShell or Command Prompt. The script detects `C:\msys64` and `target\media-build\msys64`. For a custom location, set `MSYS2_ROOT` to the folder containing `ucrt64` and `usr`. The installer requires Inno Setup. Omit `--installer` if you only need the ZIP and wheel.

```powershell
python scripts/build_local.py release --locked --zip --wheel --installer
```

**Linux or macOS** — Install Bash, a C compiler, Make, curl, and tar with xz support for the media build. On Ubuntu, install `python3-venv` if Python cannot create virtual environments.

```sh
python3 scripts/build_local.py release --locked --zip --wheel
```

Find the finished wheel in `dist/`. If Cargo already finished and only packaging failed, rerun the same command with `--skip-cargo` to reuse the compiled app. Avoid `--clean` to keep the bundled media tools. For a debug build, run `bash scripts/bundle-media-tools.sh target/debug` in Bash (MSYS2 UCRT64 on Windows).

### Test a local package

1. Quit the running app from the tray. Extract the archive into a fresh directory and keep its files together, or install the Windows setup executable.
2. Launch `speech-translate` from that directory. Open a terminal in the same directory and run `.\stctl.exe status` on Windows or `./stctl status` on Linux and macOS.
3. Select a ready speech profile and transcribe a short clip. If you bundled media tools, open a video in the subtitle editor and check the preview. Review **Setup log** for installation failures and **App log** for runtime errors.

## Compatibility

Speech Translate v2 targets **Windows 10/11**, **Linux** (X11 and Wayland), and **macOS 14+** (Apple Silicon and Intel). Primary interactive development and GPU testing in this release were performed on Windows; please open an issue if you hit platform-specific bugs on Linux or macOS.

# 💡 Contributing

Contributions are welcome. Fork the repository, create a branch, and submit a pull request, or open an issue for bug reports and feature requests. Starring the repository also helps others discover the project.

# License

This project is licensed under the MIT License — see the [LICENSE](LICENSE) file for details.

# Attribution

- [GPUI](https://github.com/zed-industries/gpui) for the native GPU-accelerated Rust UI framework
- [PyQt-Fluent-Widgets](https://github.com/zhiyiYo/PyQt-Fluent-Widgets) for Fluent Design UI inspiration
- [whisper.cpp](https://github.com/ggml-org/whisper.cpp) for local GGML Whisper inference
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) and [`csukuangfj`](https://huggingface.co/csukuangfj) for offline ONNX speech recognition models and runtimes
- [Trit](https://github.com/Hi9841/trit) and [QwenASR](https://github.com/huanglizhuo/QwenASR) for Qwen3-ASR and related CLI runtimes
- [Kyutai STT](https://github.com/kyutai-labs/delayed-streams-modeling) and [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) for streaming speech and local CPU synthesis
- [uliontse/translators](https://github.com/uliontse/translators) for web translator methods and API wrappers

# Other

Check out my related project [Screen Translate](https://github.com/Dadangdut33/Screen-Translate/), a OCR/translation and mtl reader desktop app with also a Fluent Design UI.

<p align="center">
    <img src="assets/icon.png" width="220px" alt="Speech Translate Logo">
</p>

<h1 align="center">Speech Translate</h1>

<p align="center">
    <a href="https://github.com/Dadangdut33/Speech-Translate/issues"><img alt="GitHub issues" src="https://img.shields.io/github/issues/Dadangdut33/Speech-Translate"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/pulls"><img alt="GitHub pull requests" src="https://img.shields.io/github/issues-pr/Dadangdut33/Speech-Translate"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/releases/latest"><img alt="GitHub downloads" src="https://img.shields.io/github/downloads/Dadangdut33/Speech-Translate/total?label=downloads%20(github)"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/releases/latest"><img alt="GitHub release (latest SemVer)" src="https://img.shields.io/github/v/release/Dadangdut33/Speech-Translate"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/commits/v2"><img alt="GitHub commits since latest release (by date)" src="https://img.shields.io/github/commits-since/Dadangdut33/Speech-Translate/latest"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/compare/master...v2"><img alt="GitHub commits difference between master and v2 branch" src="https://img.shields.io/github/commits-difference/dadangdut33/speech-translate?base=master&head=v2&label=commits%20difference%20with%20%40v2%20branch"></a><br>
    <a href="https://github.com/Dadangdut33/Speech-Translate/stargazers"><img alt="GitHub Repo stars" src="https://img.shields.io/github/stars/Dadangdut33/Speech-Translate?style=social"></a>
    <a href="https://github.com/Dadangdut33/Speech-Translate/network/members"><img alt="GitHub forks" src="https://img.shields.io/github/forks/Dadangdut33/Speech-Translate?style=social"></a>
</p>

Speech Translate v2 is a native, cross-platform desktop application written in **Rust** and **GPUI** for real-time speech transcription, translation, speaker diarization, live dictation, Speech-to-Speech (TTS), batch media processing, and multi-track subtitle editing. It uses a Windows 11 Fluent Design interface (Dark and Light themes) inspired by PyQt-Fluent-Widgets.

Speech Translate brings together local and cloud speech engines (`whisper.cpp`, Sherpa ONNX, Trit, Kyutai STT, Qwen3-ASR, and OpenAI-compatible APIs) with free web, DeepL, LibreTranslate, LLM, and offline translation backends inside one standalone binary suite—with no Python environment required for end users.

<p align="center">
  <img src="preview/1.png" width="700" alt="Speech Translate Transcribe Window">
</p>

<details>
  <summary>Choosing a speech model for live capture or batch processing</summary>
  <p align="center">
    <img src="preview/recommendations-live.png" width="800" alt="Live capture recommendations with CPU and GPU choices, runtime readiness and memory budgets"><br />
    Live capture reserves capacity for other apps. Recheck load after opening the apps you plan to use.<br /><br />
    <img src="preview/recommendations-batch.png" width="800" alt="Batch processing recommendations with a larger memory budget for files"><br />
    Batch processing allows larger models. The largest model that fits can still be slow on CPU.
  </p>
</details>

<details>
  <summary>Preview - Usage</summary>
  <p align="center">
    <img src="preview/s2s.png" width="700" alt="Speech-to-Speech and TTS"><br />
    Speech-to-Speech &amp; TTS routing and voice test<br /><br />
    <img src="preview/batch.png" width="700" alt="Media Hub and Batch Process"><br />
    Media Hub &amp; Batch Process<br /><br />
    <img src="preview/tools.png" width="700" alt="Window Tools and Subtitle Overlays"><br />
    Window Tools &amp; floating Subtitle Overlays<br /><br />
    <img src="preview/editor-hub.png" width="700" alt="Subtitle Editor Hub"><br />
    Subtitle Editor Hub with search, filter, sort, and pagination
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
    Backup &amp; Import — selective JSON export/restore and SQLite database integrity
  </p>
</details>

<br />

<h1>Table Of Contents</h1>

- [🚀 Features](#-features)
- [📜 Requirements](#-requirements)
- [🔧 Installation](#-installation)
  - [From Prebuilt Release / Installer](#from-prebuilt-release--installer)
  - [With pipx or uvx (Release Wheels)](#with-pipx-or-uvx-release-wheels)
  - [Install from Git with Cargo](#install-from-git-with-cargo)
  - [From Git (Development)](#from-git-development)
  - [Preparing a Release](#preparing-a-release)
- [📚 More Information](#-more-information)
- [🛠️ Development](#️-development)
  - [Workspace Structure](#workspace-structure)
  - [Setup](#setup)
  - [Running the App](#running-the-app)
  - [Building](#building)
  - [Local whisper.cpp Setup](#local-whispercpp-setup)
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
  - **[Trit](runtimes/README.md#trit-and-qwen-asr-cli) & Qwen3-ASR**: Upstream CPU/GPU binaries (explicit `CPU` or `GPU` selection) with Qwen3-ASR 0.6B/1.7B weights and an optional Linux/macOS CPU-only Qwen ASR CLI tab.
  - **[Kyutai STT](runtimes/README.md#kyutai-stt)**: Bundled CPU workers with optional CUDA 12 download (Windows/Linux x64) or Metal (Apple Silicon) for English and English/French checkpoints.
  - **Cloud & Self-hosted**: Groq, OpenAI, and custom servers implementing the OpenAI audio transcription API.
  - **[Optional speech helpers](docs/SPEECH_HELPERS.md)** — Add Silero speech detection, English or multilingual word timing with Wav2Vec2 or MMS, or Pyannote speaker turn detection to individual whisper.cpp and Sherpa ONNX profiles. Built-in processing works without these downloads. Under **Optional speech helpers → MMS · Multilingual**, choose **View 129 languages** to search the bundled list by name or code. This list describes word alignment. Your transcription model still determines which speech it can recognize.
  - Manage per-profile hallucination and repetition filters in **Settings → Filters → Profiles**.
- **Flexible translation** — Free web providers, DeepL (Free/Pro with quota display), Yandex, LibreTranslate, MyMemory, OpenAI-compatible LLMs (OpenAI, Gemini, Claude, Ollama, OpenRouter), and offline ONNX NMT. Hardcoded language tables act strictly as cached defaults; refresh upstream lists per model and translator in Settings.
- **Speech-to-Speech & TTS** — Route finalized transcripts or translations to speakers or a virtual microphone, with Pocket TTS (local CPU with INT8 option), system voices, and a unified **Voice Preview** card anchored at the bottom directly beneath each tab's voice settings (stays disabled until the chosen engine is ready).
- **Live Dictate** — Send completed transcript or translation segments to the focused text field or clipboard (`Arm Dictate` on Transcribe; focus is checked before and after recognition, and pausing or stopping disarms automatically). Use Copy on Wayland; X11 typing uses `xdotool`; macOS requires Accessibility and System Events access.
- **Floating Subtitle Overlays** — Combined, Separate, Original-only, or Translation-only transparent windows with per-window opacity, tint, pin, lock, click-through, and toolbar controls.
- **Media Hub & Batch Process** 📂 — Drop audio or video files to manage titles, tags, languages, tasks, and output formats per file. Duplicate detection flags identical files even after a rename or move.
- **Standalone Subtitle Editor & Hub** — Browse projects in the Editor Hub with search, filter, sort, and pagination before editing multiple synchronized subtitle tracks with a silent video preview (`F11` fullscreen, right-click or gear for quality/fps/opacity), waveform timeline, edge dragging, and cue timing shortcuts (`Space` play/pause, `S` stop, `Left`/`Right` ±100 ms, `Shift`+Arrow jump cue, `I`/`O` set in/out, `Ctrl`/`Cmd`+wheel/`+`/`-`/`0` zoom). Export SRT, VTT, ASS, LRC, TXT, CSV, TSV, or multi-track JSON.
- **Backup & Import** — Selectively export and restore portable JSON configuration backups across 8 Settings-aligned categories (API keys and credentials excluded by default) and run SQLite database integrity checks in **Settings → Backup & Import**.
- **Hardware Telemetry, Hotkeys, IPC & `stctl` CLI** — Live GPU/VRAM/compute status pill, global shortcuts, JSON-RPC local socket IPC, `stctl` automation CLI, and an optional OBS Browser Source caption bridge.

# 📜 Requirements

- Supported Operating Systems:

| OS | Prebuilt Release / Archive | `pipx` / `uvx` Wheel | From Git (Cargo) |
| :-: | :-: | :-: | :-: |
| Windows 10/11 (x64) | ✔️ | ✔️ | ✔️ |
| Linux (x64, glibc) | ✔️ | ✔️ | ✔️ |
| macOS 14+ (Apple Silicon) | ✔️ | ✔️ | ✔️ |

\* Python 3.9+ is only required when launching via the `pipx` / `uvx` wheel wrapper. Prebuilt archives and Cargo installs have no Python requirement.

- **System audio loopback:** Native WASAPI loopback on Windows, PipeWire/PulseAudio `.monitor` sources on Linux, and CoreAudio/virtual loopback (e.g., [BlackHole](https://github.com/ExistentialAudio/BlackHole)) on macOS.
- **Media tools (video preview, thumbnails, audio streams):** Portable releases bundle `ffmpeg` and `ffprobe` in `media-tools`. Source builds search `PATH` (or run `bash scripts/bundle-media-tools.sh target/debug` with a C toolchain, Make, NASM on x86, `curl`, and `tar`; use MSYS2 UCRT64 on Windows).
- **UI font:** Uses your OS interface font by default. Change it anytime in **Settings → Appearance → Interface font** (Segoe UI is not bundled).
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

Open **Settings → STT / ASR → Model recommendations** with the apps you normally use already running. **Recheck load** takes four samples of CPU activity, available RAM and detected GPU load and memory. The guide uses the busiest readings. Memory allowances are estimates and do not reserve memory in the OS.

- **Live capture** leaves at least half of free RAM and VRAM for other apps. It starts with compact models, accounts for the source language and avoids busy devices. **Keep GPU free** limits live suggestions to CPU for this app session. It does not change an existing profile.
- **Batch processing** allows more memory for larger models when a slower result is acceptable.

For a practical speed check, transcribe at least six phrases with a local whisper.cpp or Trit profile while your usual applications are active. Reopen the guide within five minutes. It shows recognition time per phrase and per second of audio. It favors eligible models that kept up and avoids recommending the same slow model on that device. These timings exclude translation, subtitle rendering and speech synthesis.

Use **View runtime** and **View model** to find the suggested downloads, then select the runtime and model on your profile. The **Available profiles** dropdown lists profiles ready for Live and Batch. Selecting one also opens its settings. The tabs and readiness checks stay visible while you scroll.

# 🔧 Installation

> [!IMPORTANT]
> Check the [Requirements](#-requirements) above and [local runtime setup](runtimes/README.md) for engine-specific GPU notes.

## From Prebuilt Release / Installer

These instructions apply to v2 packages. If the latest release is still 1.x, use the [v2 source build](#install-from-git-with-cargo) or select a v2 prerelease from the [release list](https://github.com/Dadangdut33/Speech-Translate/releases).

1. Download the [latest published release](https://github.com/Dadangdut33/Speech-Translate/releases/latest).
   - **Windows x64:** Use the setup executable for in-app upgrades, or extract the portable archive.
   - **Linux x64 / macOS Apple Silicon:** Extract the portable archive and keep `speech-translate`, `stctl`, `st-worker`, and `media-tools` together.
2. Launch `speech-translate`.
3. Open **Settings → STT / ASR → Model recommendations** with your usual apps running. Choose **Live capture** for low delay or **Batch processing** for files. **Keep GPU free** limits live suggestions to CPU. Use **View runtime** and **View model** to set up a matching pair, then choose the ready profile under **Available profiles**.
4. In **About**, select **Check for Updates** to view release notes. Installed Windows builds can download and verify matching SHA-256 installers directly; other platforms and portable builds link to the release page.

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

With stable Rust and the [platform build dependencies](.github/workflows/release.yml) installed:

```sh
cargo install --locked --git https://github.com/Dadangdut33/Speech-Translate.git --branch v2 st-app st-cli st-worker
speech-translate
```

For Kyutai, [build the worker](runtimes/README.md#kyutai-stt) beside the installed desktop executable. The release archives include this worker.

Replace `--branch v2` with a release tag (e.g., `--tag v2.0.0`) to pin a specific version. Make sure `ffmpeg` and `ffprobe` are on `PATH` for video preview, thumbnails, and audio stream selection. Uninstall with `cargo uninstall st-app st-cli st-worker`.

## From Git (Development)

Clone the repository and follow the [Development](#️-development) steps below if you want to hack on the Rust source or run local builds.

## Preparing a Release

Review the [v2 release checklist and local replay results](docs/RELEASE_2_0.md) before tagging. The [per-clip CSV](docs/ASR_REPLAY.csv) includes reference phrases, transcripts, timings, and export results for manual comparison.

1. Add a section at the top of [assets/changelog.txt](assets/changelog.txt) with a heading such as `[V2.0.0 Summary]` and one dash-prefixed bullet per user-visible change. Keep `Cargo.toml` workspace version and `Cargo.lock` aligned with the tag.
2. Push the matching tag (e.g., `v2.0.0`). The [release workflow](.github/workflows/release.yml) builds the Windows installer, portable archives, and platform wheels.
3. Review the generated draft before publishing. [scripts/generate_release_notes.py](scripts/generate_release_notes.py) pulls the matching changelog section, adds a comparison link, install commands, download sizes, and SHA-256 checksums.

# 📚 More Information

- [Architecture & code structure](docs/ARCHITECTURE.md) — workspace layering, React-to-GPUI guide, and module map.
- [Local speech runtimes guide](runtimes/README.md) — `whisper.cpp`, Kyutai STT, Trit, Qwen ASR CLI, imports, and source builds.
- [Changelog](assets/changelog.txt) — release history (also bundled inside **About** for offline viewing).
- [Project Wiki](https://github.com/Dadangdut33/Speech-Translate/wiki) — additional usage notes and background documentation.

# 🛠️ Development

## Workspace Structure

```text
crates/
├── st-core       # Domain model, SQLite storage, Backup/Import, profiles, language cache, subtitles I/O
├── st-models     # Curated + HF model discovery, resumable SHA-256 downloader, runtime packs, telemetry
├── st-audio      # CPAL mic & loopback capture, 512-sample VAD, Symphonia/OPUS decoding, playback
├── st-asr        # whisper.cpp, Sherpa ONNX (7 families), Trit/Qwen/Kyutai, Cloud ASR, diarization
├── st-translate  # Free web translators, DeepL, Yandex, LibreTranslate, LLM, and offline ONNX NMT
├── st-tts        # Pocket TTS, system voices, TTS routing, and Voice Preview helpers
├── st-ipc        # Local socket JSON-RPC IPC server/client and OBS Browser Source caption bridge
├── st-hotkeys    # Cross-platform global shortcuts with IPC fallback
├── st-ui         # GPUI Fluent Design UI, Settings, overlays, Media Hub, and Subtitle Editor
├── st-app        # Desktop entry point (`speech-translate`) and system tray integration
├── st-cli        # Companion IPC CLI (`stctl`)
└── st-worker     # Isolated inference worker process (`st-worker`)
```

## Setup

1. Install **Rust** (stable, Edition 2024) and the platform system dependencies listed in [`.github/workflows/release.yml`](.github/workflows/release.yml).
2. Clone the repository:
   ```sh
   git clone https://github.com/Dadangdut33/Speech-Translate.git
   cd Speech-Translate
   ```
3. (Optional) Bundle `ffmpeg`/`ffprobe` into `target/debug/media-tools` with `bash scripts/bundle-media-tools.sh target/debug` if they are not already on `PATH`.
4. (Optional) Build the [Kyutai workers](runtimes/README.md#building-kyutai-from-source) beside the executable to enable the Kyutai tab in source builds.

## Running the App

```sh
# Run the desktop app in dev mode
cargo run -p st-app

# Control a running instance from the terminal via IPC
cargo run -p st-cli -- status
cargo run -p st-cli -- clear-subtitles
cargo run -p st-cli -- profile list
cargo run -p st-cli -- model list
```

## Building

```sh
# Build the desktop app, companion CLI, and worker binaries together
cargo build -p st-app -p st-cli -p st-worker

# Run workspace checks and tests
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo test --workspace
```

## Local whisper.cpp Setup

The default desktop build uses external `whisper.cpp` executables so you can install, switch, or update runtimes without recompiling the app.

1. Open **Settings → STT / ASR → whisper.cpp** and install or build a compatible CPU or GPU runtime pack. See [local runtime setup](runtimes/README.md) for compiler requirements and archive imports. If you already have `whisper-cli` on `PATH`, switch runtime resolution mode to **System**.
2. Download a compatible GGML model and select it in your profile.
3. Choose **CPU** or **GPU** in **Compute Device & Runtime** (only installed runtimes can be activated). When available, the app uses `whisper-server` to keep weights loaded between requests and falls back to `whisper-cli`.

Optional Cargo features `whisper-vulkan`, `whisper-cuda`, and `whisper-metal` embed a backend for developer builds; leave them disabled for the managed runtime workflow.

## Local voice quality

In **Settings → TTS / S2S**, choose a voice trained for the language you want to hear. Test the same sentence at normal speed when comparing settings.

- **Piper and Kokoro** share a phonemizer setting on each profile. A phonemizer converts spelling into speech sounds. On Windows, install the eSpeak NG pack in the engine's runtime section. On Linux or macOS, install eSpeak NG with your package manager and use automatic runtime resolution, or browse to the executable. **Automatic** uses built-in rules when eSpeak NG is unavailable and for some scripts. Those rules provide approximate pronunciation. Choose **eSpeak NG only** to catch setup failures.
- **Piper** reads the pronunciation method, speaker list and inference settings from the voice's companion `.onnx.json`. Keep model defaults enabled initially. Adjust the sentence pause separately. Text models bypass eSpeak NG.
- **Kokoro** can switch speakers when the preview or live language changes. Turn off automatic speaker matching to keep a particular voice. For Dutch, choose a Dutch Piper or Pocket TTS model.
- **Pocket TTS** uses its own pronunciation system. Try the recommended voice for the model, then adjust one generation setting at a time. Use **Reset defaults** to return to model settings. Playback speed also changes pitch for this engine.

## Compatibility

Speech Translate v2 targets **Windows 10/11**, **Linux** (X11 and Wayland), and **macOS 14+** (Apple Silicon and Intel). Primary interactive development and GPU testing in this release were performed on Windows; please open an issue if you hit platform-specific bugs on Linux or macOS.

# 💡 Contributing

Contributions are welcome. Fork the repository, create a branch, and submit a pull request, or open an issue for bug reports and feature requests. Starring the repository also helps others discover the project.

# License

This project is licensed under the MIT License — see the [LICENSE](LICENSE) file for details.

# Attribution

- [GPUI](https://github.com/zed-industries/zed) for the native GPU-accelerated Rust UI framework
- [PyQt-Fluent-Widgets](https://github.com/zhiyiYo/PyQt-Fluent-Widgets) for Fluent Design UI conventions and inspiration
- [whisper.cpp](https://github.com/ggml-org/whisper.cpp) for local GGML Whisper inference
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) and [`csukuangfj`](https://huggingface.co/csukuangfj) for offline ONNX speech recognition models and runtimes
- [Trit](https://github.com/Hi9841/trit) and [QwenASR](https://github.com/huanglizhuo/QwenASR) for Qwen3-ASR and related CLI runtimes
- [Kyutai STT](https://github.com/kyutai-labs/delayed-streams-modeling) and [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) for streaming speech and local CPU synthesis
- [uliontse/translators](https://github.com/uliontse/translators) for web translator parameter schemas and language references

# Other

Check out my related project [Screen Translate](https://github.com/Dadangdut33/Screen-Translate/), a Fluent Design screen OCR and translation desktop app.

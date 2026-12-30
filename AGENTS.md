# Project Guidance — Speech Translate v2 (Rust + GPUI)

This file is the shared source of project guidance for **Codex, Claude Code, Gemini CLI, GitHub Copilot, and other coding agents**.
`CLAUDE.md`, `GEMINI.md`, and `.github/copilot-instructions.md` reference this file — update shared guidance here rather than duplicating it across agent-specific files.

---

## 1. Purpose, Platforms & Tech Stack

**Speech Translate v2** is a high-performance, cross-platform desktop application for real-time speech transcription, translation, speaker diarization, Speech-to-Speech (TTS), batch audio/video processing, and standalone subtitle alignment.

- **Target Platforms:** **Windows** (10/11, D3D11 + DWM/Mica, WASAPI loopback), **Linux** (X11 & Wayland, Vulkan/Blade, PipeWire/PulseAudio/ALSA), and **macOS** (Apple Silicon & Intel, Metal, CoreAudio/ScreenCaptureKit). Prioritize easy installation and consistent behavior across all three OSes.
- **Language & Edition:** Rust (Edition **2024**, `resolver = "3"`).
- **UI Framework:** **GPUI `0.3.0`** (`gpui` + `gpui_platform`), strictly styled after **PyQt-Fluent-Widgets / Screen Translate** (Windows 11 Fluent Design in both Dark and Light themes). Do not mix unrelated GUI frameworks into the app.
- **Persistence:** Bundled SQLite (`rusqlite`) + JSON profile/cache files stored cleanly under a user-changeable `{base_dir}` hierarchy (`{base_dir}/models`, `{base_dir}/runtimes`, `{base_dir}/hallucinations`, `{base_dir}/exports`, `{base_dir}/cache`, `{base_dir}/logs`).
- **Async & Inference:** `tokio` multi-threaded runtime + isolated worker process (`st-worker`) for local ASR/ONNX/TTS runtimes so heavy model memory can be monitored and auto-unloaded cleanly without bloating the main UI process.

---

## 2. Workspace Architecture Map

- `crates/st-core/`: Pure domain & storage layer (zero UI dependencies) — `AppConfig` (`config.rs` + `config/{appearance,media,network,system}.rs`), `AppPaths`, `AppDatabase` (SQLite), `ProfileStore` (`profile.rs` + `profile/{asr,translator,tts}.rs`), `ModelSpec`, `HallucinationFilterPack` (`base_hallucination_filter.json`), `HotkeyTaskEntry`, `CustomTask` pipelines, `OverlayToolbarItem`, `LanguageCache` (`lang_cache.rs` + `lang_cache/asr.rs`), `Transcript` / `Subtitle` import & export (SRT/VTT/ASS/LRC/JSON).
- `crates/st-models/`: Curated + custom user `ModelRegistry`, HuggingFace/GitHub model downloader with resume/cancel/progress, GPU/CPU/VRAM hardware telemetry, managed runtime packs (`runtimes.rs` + `runtimes/{types,inspect,assets,install,tests}.rs`), `WorkerManager` memory & idle auto-unload policy.
- `crates/st-audio/`: Cross-platform `cpal` microphone & system loopback audio capture, energy/Silero VAD, Symphonia audio/video decoding (WAV/MP3/FLAC/OGG/OPUS/MP4/MKV), sound cue playback.
- `crates/st-asr/`: Whisper.cpp (`whisper-rs`), WhisperX alignment, ONNX Runtime (`ort` — Parakeet, Canary, Moonshine, SenseVoice, Zipformer), Cloud OpenAI-compatible ASR (Groq, OpenAI, Deepgram, AssemblyAI, custom), online speaker diarization.
- `crates/st-translate/`: 39 free web translators (`web_free.rs` + `web_free/{providers,backends,languages}.rs`, porting parameter schemas & dynamic language discovery from `uliontse/translators`), DeepL (official Free/Pro + quota), OpenRouter & OpenAI-compatible LLMs, LibreTranslate, Offline ONNX NMT, full proxy collection routing.
- `crates/st-tts/`: Local ONNX TTS (Kokoro, Piper) & Cloud TTS (Edge TTS, ElevenLabs) + Speech-to-Speech synthesis.
- `crates/st-ipc/`: Cross-platform local socket IPC server (`interprocess`) and optional OBS caption HTTP bridge.
- `crates/st-hotkeys/`: Cross-platform global hotkey registration (`global-hotkey`) with graceful fallback to IPC triggers (`stctl --action <name>`) on Wayland or macOS without Accessibility permissions.
- `crates/st-ui/`: GPUI Fluent application shell (`app_view.rs` + `app_view/{startup,navigation,profiles,capture,live_pipeline,ipc_handler,shell}.rs`), `AppState` (`state.rs` + `state/{types,editor,languages,audio,readiness,persistence,history,projects}.rs`), thin re-export facades over the extracted `gpui-fluent-widgets` crate (`fluent.rs` + `fluent/*`, `text_input.rs`, `anim.rs`, `columns.rs`, composite `icons.rs` serving `app/icon.png` + `gpui_fluent_widgets::FluentAssets`), multi-monitor OS popup dropdowns (`dropdown_window.rs`), floating bilingual/split Subtitle Overlays (`overlay.rs` + `overlay/{subtitle,toolbar,context_menu}.rs`), standalone NLE-style Subtitle Editor (`editor_window.rs` + `editor_window/{confirm,style,timecode,tracks,video,timeline,transport}.rs` + `studio/{home,panels,delivery,edits,tests}.rs`), Hotkeys/Custom Tasks/Toolbar modals (`task_editor_window.rs` + `task_editor_window/*`), Onboarding/Changelog modals (`general_modals.rs` + `general_modals/*`), Contributors & Commits GitHub modal (`repo_activity_window.rs`), OS window helpers (`platform.rs` + `platform/*`), pages (`pages/*`, with `settings/`, `settings_more/`, `settings_extra/`, `batch/`, `runtimes_ui/`, and `live/` decomposed into submodules).
- `crates/st-app/`: Single-instance desktop entry point, system tray integration (`tray-icon`), CLI argument forwarding.
- `crates/st-cli/`: `stctl` CLI client for IPC automation (`stctl status`, `stctl --action <ipc-name>`, `stctl record toggle`).
- `crates/st-worker/`: Isolated inference worker binary managed by `WorkerManager`.
- `docs/ARCHITECTURE.md`: Full crate layering DAG, React-to-GPUI guide, module map, and decomposition conventions.
- `assets/` & `.github/`: Embedded sound cues, `.github/FUNDING.yml`, CI & cross-platform release workflows (`.github/workflows/`).

---

## 3. Commands (Run from Repository Root)

```bash
# Fast compile check across all crates, binaries, and tests
cargo check --workspace --all-targets

# Fast targeted headless tests (~1-3s after initial build; no display required!)
cargo test -p st-ui --test ui_smoke_all_pages
cargo test -p st-ui --test text_input_behavior
cargo test -p st-core --test hotkeys_and_custom_tasks
cargo test -p st-core --test settings_and_storage

# Full workspace unit + integration test suite
cargo test --workspace

# Linting & formatting
cargo fmt --all -- --check
cargo clippy --workspace --all-targets

# Build desktop app, CLI, and worker binaries
cargo build -p st-app -p st-cli -p st-worker

# Run desktop app in dev mode
cargo run -p st-app
```

---

## 4. Rust & GPUI 0.3 Engineering Best Practices (Strict Invariants)

### Modularity, File Size & Module Facades (Strict Conventions)
See `docs/ARCHITECTURE.md` for the full module map and React-to-GPUI mental model.
- **Target module size:** Aim for **200–800 lines** per `.rs` file. Do not grow any single file past **~1,000–1,200 lines** or any single render/logic function past **~400–500 lines** — split by semantic feature (tab, card, step, or domain action), never by syntax kind (`structs.rs` / `impls.rs`).
- **Modern Rust 2024 facades (`foo.rs` + `foo/`, no `mod.rs`):** When decomposing a module, keep `foo.rs` as a thin facade declaring child modules and re-exporting public items (`pub use` / `pub(crate) use`) so external import paths remain flat and stable. Do not introduce new `mod.rs` files.
- **Borrowed `*Ctx<'a>` structs over giant tuples or wide parameter lists:** When extracting a sub-component renderer (e.g., `render_web_tab`, `render_live_drawer`, `render_step_engine`), pass a cohesive private `struct FooCtx<'a>` rather than 10+ positional arguments or 30-element destructured tuples.
- **Separate layout from side effects:** Put async tasks, network/download logic, and modal orchestration into focused `actions.rs` submodules or domain `impl AppState` / `impl SpeechTranslateApp` files (`state/*`, `app_view/*`) rather than embedding them inline inside long `render_*` trees.
- **Minimal visibility:** Prefer `pub(super)` and `pub(in crate::...)` between sibling submodules instead of widening internal helpers to `pub`.
- **Update relative `include_str!` / `include_bytes!` paths when nesting files:** Moving code into a child folder shifts relative asset paths up one directory level (`../../../assets/...` → `../../../../assets/...`).

### Concurrency, Locking & Main-Thread Safety
- **Never block the GPUI main thread:** All network requests (`reqwest`), model downloads, ASR/translation/TTS inference, audio decoding, and filesystem scans MUST run on `tokio_rt`, `std::thread::spawn`, or `st-worker`, signaling completion via `state.lock().notify_ui()` (or `cx.spawn` + oneshot).
- **Never run blocking native dialogs (`rfd::FileDialog`) on GPUI's main thread:** Synchronous Win32/AppKit modal message pumps re-enter GPUI window activation callbacks and panic with `RefCell already borrowed`. Always spawn `rfd` calls inside `std::thread::spawn` and marshal results back through `Arc<Mutex<AppState>>` + `notify_ui()`.
- **Short lock scopes on `Arc<Mutex<AppState>>`:** Clone the minimal snapshot you need inside a tight `{ let s = state.lock(); ... }` block and drop the guard BEFORE calling `cx.open_window`, `cx.notify`, `window.focus`, `DropdownPopupWindow::open`, or spawning threads. Never hold the `AppState` mutex across `.await` points or GPUI window callbacks.
- **No `.unwrap()` / `.expect()` on fallible runtime I/O, network, or user input:** Handle missing models, missing API keys, unreachable proxies, unavailable audio devices, and missing OS permissions gracefully with clear `BannerNotice` feedback and disabled `ActionGuard` tooltips.

### GPUI Rendering, Text Shaping & Windows
- **Never pass newlines (`\n` or `\r`) to `window.text_system().shape_line(...)`:** GPUI `0.3.0` panics with `text argument should not contain newlines`. Single-line inputs MUST sanitize both display values and placeholders via `FluentTextInput::sanitize_for_single_line` (preserving 1:1 character counts so caret/selection indices stay exact).
- **Multi-monitor & mixed-DPI popup windows:** Always build ComboBoxes with `combo_trigger(...)` (which embeds `trigger_bounds_tracker()`) + `popup_anchor_below_click(...)` + `DropdownPopupWindow::open(...)`. Never clamp screen coordinates with `.max(8.0)` — secondary monitors to the left or above the primary display have **negative virtual coordinates**! Always clamp against the active monitor's work area and auto-flip above/below the trigger.
- **Single-instance windows & clean release hooks:** Every secondary or modal window (`SubtitleOverlayWindow`, `SubtitleEditorWindow`, `HotkeyTaskEditorWindow`, `CustomTasksManagerWindow`, `CustomTaskEditorWindow`, `ToolbarItemEditorWindow`, `RepoActivityWindow`, `DropdownPopupWindow`) MUST store its `Option<AnyWindowHandle>` in `AppState`, focus/reuse or replace on reopen, and clear its handle in `cx.on_release(...)`.
- **Close-to-tray behavior:** Respect `config.close_to_tray` (enabled by default) in `on_window_should_close` — hide cleanly to tray instead of terminating unless `state.lock().quitting` is true.
- **Cross-platform OS gating:** Gate Win32 (`windows-sys`), macOS (`objc2`/AppKit), and Linux (`x11`/`wayland`) APIs behind `#[cfg(target_os = "...")]` with clean safe fallbacks in `crates/st-ui/src/platform.rs`. Account for Wayland window-positioning/hotkey limits and macOS Accessibility/Screen Recording permissions; preserve CLI/IPC (`stctl --action <name>`) parity everywhere.

### Storage, Security & Test Isolation
- **Unified `{base_dir}` layout:** All app-managed paths (`models`, `runtimes`, `hallucinations`, `exports`, `cache`, `logs`, SQLite DB) MUST resolve from `AppPaths` (`AppPaths::resolve_from_base`). Never hardcode checkout-relative paths in production code; bundle default assets (`base_hallucination_filter.json`, `.github/FUNDING.yml`, SVG icons, sound cues) via `include_str!` / `include_bytes!` so release binaries work standalone.
- **Never log secrets or private user data unnecessarily:** Never print API keys, proxy credentials, or raw clipboard/transcript contents to `INFO` logs.
- **Preserve schema compatibility:** Use `#[serde(default)]` on every newly added config/profile/task field so existing SQLite & JSON user configs migrate seamlessly without data loss.
- **Isolated tests only:** Tests MUST use `AppState::init_in_dir(..., Some(temp_dir))` and `SpeechTranslateApp::new_headless(...)` — never touching real user AppData/SQLite config, live OS hotkeys, tray icons, audio hardware, or live external networks.

---

## 5. Fluent Design UI & Style Guide (PyQt-Fluent-Widgets / Screen Translate Parity)

Follow these visual & UX standards strictly on every page, card, and modal:

- **Theme & Semantic Tokens (`crates/st-ui/src/fluent.rs`):** Always read colors from `FluentTheme::from_mode(theme_mode)` (`bg_window`, `bg_canvas`, `bg_card`, `bg_control`, `bg_control_hover`, `bg_input`, `bg_popup`, `border_subtle`, `border_control`, `text_primary`, `text_secondary`, `text_muted`, `accent`, `accent_hover`, `accent_text`, `success`, `warning`, `danger`). Every screen MUST look crisp in **both Dark (`#202020`/`#2b2b2b`, cyan `#22d3ee`) and Light (`#f3f3f3`/`#ffffff`, Fluent blue `#0078d4`) themes**.
- **Reusable Fluent Primitives:**
  - `group_box(t)` & `setting_card(t, icon, title, subtitle, control)` for structured settings cards.
  - `settings_page_header(t, title, subtitle, actions)` for every Settings page header (`max_w(px(560.0))` wrapping title+subtitle + `flex_shrink_0()` right actions so text NEVER overflows into buttons).
  - `combo_trigger(t, label, is_open)` + `DropdownPopupWindow` for ALL dropdowns (never fake a dropdown with a cycling button, and never render inline dropdowns that get clipped by parent containers!).
  - `guarded_btn(...)` / `guarded_icon_btn(...)` with `ActionGuard` so unavailable actions render visibly disabled with a clear hover tooltip explaining *why* they cannot run yet.
  - `fluent_switch`, `fluent_checkbox`, `pivot_tab`, `fluent_divider`, `fluent_download_progress_card`, and `fluent_pagination_bar` (ALL tables MUST be paginated!).
- **Visible Scrollbars:** GPUI's `.overflow_scroll()` / `.overflow_y_scroll()` does NOT draw native OS scrollbars. Always pair scrollable containers (`settings-body-scroll`, `settings-nav-scroll`, `about-scroll`, modal lists) with a persistent `ScrollHandle` + `fluent_v_scrollbar` (and `fluent_h_scrollbar` for wide Settings bodies).
- **Row & Section Dividers:** Separate table rows and logical toolbar groups cleanly with subtle `.border_b_1().border_color(t.border_subtle)` and `fluent_divider(t)`.
- **Smooth Motion:** Drive page transitions, sliding active nav indicators, collapsible sidebars, and popup entrance animations via `UiAnimator` / `window.request_animation_frame()`, always honoring `config.animations` (`enabled`, `preset`, `popup_motion`, `page_transitions`, etc.).
- **Icons & Copy Hygiene:**
  - **ZERO emojis** anywhere in UI labels, buttons, tabs, or dialogs — use crisp monochrome embedded SVGs via `fluent_icon("name", size, color)` from `crates/st-ui/src/icons.rs`.
  - **ZERO GitHub issue numbers (`#XX`)** in user-facing UI text.
  - **ZERO AI-sounding buzzwords or marketing fluff** (e.g., avoid phrases like "Zero-key ready", "AI-powered magic", etc.) — use concise, direct desktop utility copy.
- **Visual & Feature References:**
  - Fluent widget conventions & UX patterns: **PyQt-Fluent-Widgets** (`https://github.com/zhiyiYo/PyQt-Fluent-Widgets`) and **Screen Translate** (`W:\Codes\Personal\Python\Screen-Translate` when available locally).
  - Free web translator parameter schemas & language codes: **`uliontse/translators`** (`https://github.com/uliontse/translators`).
  - GPUI `0.3.0` headless testing & element APIs: `gpui::TestAppContext`, `#[gpui::test]`, `VisualTestContext`.
  - Project architecture & roadmap docs: see `README.md`, `crates/st-core/assets/base_hallucination_filter.json`, and `.github/FUNDING.yml`.

---

## 6. Verification & Testing Discipline

Conserve time and run checks proportionally to the risk of the change:

- **Small copy, icon, or color tweaks:** `cargo check -p st-ui` is sufficient unless layout structure changed.
- **Any UI page, Settings section, text input, scrollbar, or modal change:** Run the fast headless GPUI render sweep:
  ```bash
  cargo test -p st-ui --test ui_smoke_all_pages
  cargo test -p st-ui --test text_input_behavior
  ```
  `ui_smoke_all_pages` renders **every top-level page, every Settings section, every ASR/Translator tab (including multi-line OpenRouter & Proxy inputs), and every modal window in both Dark and Light themes** headlessly in ~2 seconds!
- **Any config, SQLite, proxy, hotkey, custom task, hallucination filter, or language catalog change:** Run the targeted `st-core` integration tests:
  ```bash
  cargo test -p st-core --test hotkeys_and_custom_tasks
  cargo test -p st-core --test settings_and_storage
  ```
- **Broad refactors, dependency updates, or release prep:** Run full `cargo test --workspace`, `cargo build -p st-app -p st-cli -p st-worker`, and a live `speech-translate` + `stctl status` smoke test where a display is available.
- **Honest reporting:** Always report exactly which checks ran (and which were skipped), the OS tested, and any pre-existing warnings or failures. Never claim cross-platform runtime validation from compiling on a single OS alone.

---

## 7. Git, Atomic Commits & Changelog Discipline

- **Atomic commits on branch `v2`:** Never lump unrelated changes into one giant commit. Split logically by concern (e.g., `fix(core): ...`, `feat(ui): ...`, `test(ui): ...`, `docs: ...`). Preserve unrelated user changes and never commit build artifacts (`target/`, logs, temporary SQLite files).
- **Changelog style (for release notes):** Keep bullets concise, high-level, and end-user-focused in plain language (avoid internal struct/crate names or intermediate fixes for unreleased bugs).

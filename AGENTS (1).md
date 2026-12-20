# AGENTS.md — RustBoard Project Instructions

## 1. Project Identity

- Project name: **RustBoard**.
- Product: a lightweight, native Windows desktop soundboard.
- Primary language: Rust.
- Target platform: Windows 10 and Windows 11, 64-bit (x86_64).
- Product mode: **local-only and offline at runtime**.
- Primary priorities, in order: correctness, reliable audio playback, low resource usage, privacy, maintainability, and UI polish.

RustBoard lets a user import local audio files, organize them into soundboard buttons and categories, play multiple sounds at once, control playback and volume, and trigger sounds using configurable global keyboard shortcuts.

## 2. Windows 10 and Windows 11 Compatibility (Mandatory)

RustBoard must support **both Windows 10 x64 and Windows 11 x64**. They are equal first-class targets; do not prioritize one by making the other unsupported.

- Minimum Windows 10 target: Windows 10, version 22H2 (build 19045), x64.
- Also support Windows 11 x64 on currently supported Windows 11 releases.
- Use the `x86_64-pc-windows-gnu` target with the MSYS2 UCRT64 / MinGW-w64 toolchain. Do not require MSVC, Visual Studio, Visual Studio Build Tools, or the MSVC linker. If a dependency makes GNU impractical, stop and explain the specific blocker before changing toolchains.
- Do not use Windows 11-only APIs or assume Windows 11-only behavior.
- When using Windows APIs, check their minimum supported client version and use APIs available on the Windows 10 minimum target.
- Check the minimum Windows version of every selected crate, native dependency, codec, and bundled runtime before adopting it. Replace or configure any dependency that would exclude the Windows 10 target.
- Keep audio output, device enumeration, file dialogs, window handling, tray behavior, and global hotkeys compatible with both operating systems. Treat optional features such as the system tray as optional if a reliable cross-version implementation is not available.
- Do not claim that a feature works on both operating systems merely because it compiles. Record build checks separately from runtime tests.

### Required Windows Compatibility Test Matrix

Before declaring a release compatible, test the same release build on: 

1. Windows 10 22H2 x64.
2. Windows 11 x64.

On both systems, verify application startup, audio import/playback, simultaneous playback, Stop All, volume controls, global hotkeys while minimized, configuration persistence, and graceful handling of missing audio files and disconnected output devices.

If only one operating system is available for testing, state clearly which one was tested and which one remains unverified. Do not claim full dual-version compatibility until both have been tested.

### Build Toolchain

- Build Windows x64 releases with `x86_64-pc-windows-gnu`.
- Development/build environment: Rust GNU toolchain and MSYS2 UCRT64 with MinGW-w64 GCC.
- The build machine needs the GNU linker/compiler toolchain; end users must not need MSYS2, GCC, MSVC, or Visual Studio Build Tools to run the released application.
- Typical release command: `cargo build --release --target x86_64-pc-windows-gnu`.
- Confirm the actual target with `rustc -vV` and `rustup show`.

## 3. Offline and Privacy Requirements

These requirements are mandatory:

- The released application must work without an internet connection after it has been built/installed.
- Do not add cloud services, accounts, authentication, online databases, remote APIs, cloud storage, telemetry, analytics, crash-report uploads, ads, or automatic update checks.
- Do not make network requests at startup, during normal use, or in the background.
- Do not load fonts, icons, images, scripts, themes, or other assets from the internet. Bundle required assets or use system resources.
- Keep sound files, settings, and metadata on the local computer. Never upload user audio.
- Do not add online features unless the user explicitly changes this project requirement.
- Explain accurately that Cargo may need internet access during initial dependency resolution/download and build. This is a development/build-time requirement, not an application runtime requirement.
- Keep `Cargo.lock` committed for reproducible dependency resolution. Do not claim that a clean machine can build offline unless dependencies have been cached or vendored.

## 4. Preferred Technology

Use a native Rust desktop stack:

- `eframe` / `egui` for the desktop window and user interface.
- `rodio` for audio playback and mixing, with codec features explicitly reviewed.
- `cpal` when needed for audio device enumeration and output-device integration.
- `global-hotkey` for global shortcuts if it integrates reliably with the selected `eframe` / `winit` event loop. If it does not, evaluate a small Windows-native implementation using the Windows `RegisterHotKey` API through the `windows` crate. Keep hotkeys behind a small abstraction so the UI and audio engine do not depend on a specific backend.
- `rfd` for native file dialogs.
- `serde` and `serde_json` for local configuration.
- `directories` for application data/configuration paths.
- `thiserror` for typed errors where useful.
- `tracing` only if useful for local diagnostics; logs must remain local and must not contain private audio contents.

Before adding or upgrading a crate:
1. Check its current documentation and compatibility with the project's Rust toolchain and other dependencies.
2. Prefer stable, maintained crates and a small dependency footprint.
3. Enable only the features actually required.
4. Avoid adding dependencies for trivial functionality that can be implemented clearly with the standard library.
5. Explain significant dependency choices in the implementation notes or README.

Do not use Electron, a browser-based UI, a cloud backend, or a web frontend for the desktop application.

## 5. Core Functional Requirements

### Soundboard

- Show imported sounds as clearly labeled buttons in a responsive grid.
- Each sound has a stable ID, display name, local file path, category, button color, favorite state, optional hotkey, volume, and loop setting.
- Support adding, renaming, removing, searching, filtering, favoriting, and reordering sounds.
- Allow the user to organize sounds into editable categories.
- Detect duplicate imports sensibly and explain what will happen rather than silently creating confusing duplicates.
- Handle missing or moved files gracefully. Never crash or silently erase the sound's configuration because its file is unavailable.

### Audio Playback

- Support simultaneous playback of multiple sounds.
- Provide Play, Stop, Stop All, per-sound volume, master volume, and loop controls.
- Provide a configurable maximum number of simultaneous playbacks, with a conservative default (for example, 16). Explain or visibly indicate when the limit is reached.
- Keep playback state accurate when a sound naturally ends, is stopped, or fails to decode.
- Handle invalid, unsupported, truncated, or missing audio files without crashing.
- Determine supported formats from the selected decoder and enabled crate features. At minimum, test common formats such as WAV and MP3; add OGG/FLAC only when the selected build configuration supports them.
- Do not promise support for a format until it has been verified by a test file.

### Global Hotkeys

- Allow a user to assign, change, clear, and unregister a global shortcut for a sound.
- Global shortcuts must work while RustBoard is minimized or not focused.
- Detect duplicate shortcuts inside RustBoard and report registration failures from Windows.
- Do not silently replace another sound's shortcut.
- Provide sensible defaults only if they do not create avoidable conflicts. Let users configure alternatives.
- Explain that some globally registered key combinations may be reserved by Windows or other applications and may be consumed while registered.
- Register and unregister shortcuts cleanly during application startup, settings changes, and shutdown.
- A hotkey failure must not crash the application or disable normal mouse playback.

### Output Device

- Enumerate available output devices and let the user select one where supported by the audio backend.
- Persist a device identifier or best-effort device name, but handle device IDs/names changing between sessions.
- If the selected device is missing or disconnected, show a clear error and offer a safe fallback to the default device.
- Switching devices must not leave stale streams, deadlocks, or orphaned playback threads.
- Do not create or install a virtual audio driver. Existing Windows devices, including a user-installed virtual cable, may be selected if exposed by the operating system.

### Local Settings

- Persist configuration locally, preferably as versioned JSON under the operating system's application configuration directory.
- Persist sound entries, categories, ordering, hotkeys, volume settings, loop settings, selected output device, and UI preferences.
- Use safe writes (for example, write a temporary file and then replace the old file) to reduce corruption risk.
- Handle missing, malformed, and older-version configuration files with clear recovery behavior.
- Never overwrite a valid configuration with defaults merely because a read operation failed.
- Do not delete user audio files when a sound entry is removed. Removing an entry should only remove its reference from RustBoard unless the user explicitly requests file deletion and confirms it.

## 6. Architecture Guidelines

Keep the application modular. Adapt this structure when implementation evidence justifies a change, but do not put the entire application in `main.rs`.

Suggested structure:

```text
src/
  main.rs
  app.rs
  model/
    mod.rs
    sound.rs
    category.rs
    settings.rs
  ui/
    mod.rs
    sidebar.rs
    soundboard.rs
    sound_editor.rs
    controls.rs
    settings.rs
  audio/
    mod.rs
    engine.rs
    device.rs
    commands.rs
  hotkeys/
    mod.rs
    manager.rs
  persistence/
    mod.rs
    config.rs
  error.rs
```

Architecture rules:

- Keep UI, domain models, persistence, hotkey registration, and audio playback responsibilities separate.
- Use a dedicated audio-engine worker/thread or another well-justified design so file I/O, decoding, and playback management do not freeze the UI.
- Communicate with the audio engine through typed commands/events or channels. Avoid sharing mutable audio objects directly across unrelated UI components.
- Keep audio stream and playback ownership clear. Ensure stop, loop, volume, and device-switch operations are deterministic.
- Do not perform disk I/O, lengthy decoding, or blocking device enumeration inside an immediate-mode UI frame.
- Avoid busy-wait loops and excessively frequent polling.
- Use stable IDs for sounds and playback instances. Do not use a sound's display name as its identity.
- Keep error types informative and propagate errors to the UI without panicking.
- Avoid `unwrap()` and `expect()` in normal runtime paths. They are acceptable only for genuinely impossible invariants with a clear explanation, and should generally be replaced with proper error handling.
- Do not introduce `unsafe` code unless strictly necessary. If Windows APIs require it, isolate it in a small module and document the safety invariants.

## 7. UI and UX Guidelines

- Use a polished, compact dark theme inspired by desktop audio tools, without copying another product's interface.
- Main layout: sidebar/navigation, search and category filters, soundboard grid, and playback controls.
- Include clear controls for Add Sound, Stop All, and master volume.
- Make buttons readable and usable at common Windows scaling settings.
- Support window resizing and sensible minimum dimensions.
- Provide empty states, loading/working feedback where appropriate, and understandable error messages.
- Keep the UI responsive while audio is playing or hotkeys are being processed.
- Avoid remote fonts or assets. If custom assets are used, store them in the repository and document their licenses/source.

## 8. Performance Targets

The application should be comfortable on modest Windows laptops, including a system around an AMD Ryzen 3 5300U with 12 GB RAM.

- Keep idle CPU use low; avoid needless polling and animation.
- Avoid loading every large audio file fully into memory without a clear reason.
- Release decoder and playback resources when no longer needed.
- Avoid unnecessary background services and child processes.
- Prefer a release build for performance measurements.
- Measure before optimizing. Do not sacrifice correctness for speculative micro-optimizations.

## 9. Development Workflow

At the start of a task:

1. Inspect the repository, existing files, Rust toolchain, and current project state.
2. Read this `AGENTS.md` and the relevant source files before editing.
3. Summarize the implementation plan and identify any compatibility risks.
4. Make the smallest coherent change that advances the current milestone.

After changes, run the relevant checks available in the environment:

```bash
cargo fmt --all -- --check
cargo check
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release
```

If a command is unavailable or fails because the host is not Windows, explain the limitation. Do not claim Windows-specific functionality has been fully tested on a non-Windows host.

Additional rules:

- Run checks after each meaningful milestone, not only at the end.
- Fix compile errors before adding more features.
- Add unit tests for model validation, configuration migration, hotkey conflict logic, and other testable business logic.
- Use manual Windows testing for global hotkeys, audio-device switching, minimize/background behavior, and supported codecs.
- Do not claim a feature is complete until it has been implemented and verified. Distinguish code compilation from real Windows runtime testing.
- Keep `README.md` current with prerequisites, build/run instructions, supported formats, settings location, and known limitations.
- Keep `Cargo.lock` current when dependencies change.
- Do not run destructive commands, delete user data, or overwrite existing project files without inspecting them first.
- Do not make Git commits, push branches, or publish releases unless the user explicitly asks.

## 10. Milestones

Implement incrementally. Do not attempt to build every feature in one unverified pass.

1. **Foundation:** create the Rust project, establish the UI shell, error handling, and local configuration model. Confirm it compiles.
2. **Audio MVP:** import one local file, play it, stop it, play several sounds concurrently, and implement Stop All and volume controls.
3. **Sound management:** persist entries, rename/remove entries, categories, search, favorites, and ordering.
4. **Global hotkeys:** register, change, unregister, detect conflicts, and verify behavior while minimized on Windows.
5. **Output devices:** enumerate/select devices and recover safely when a device disappears.
6. **Polish and release:** refine UI, test supported codecs, run quality checks, document limitations, and build a Windows x64 release executable.

At the end of each milestone, report:
- What was implemented.
- Files created or changed.
- Commands/tests run and their actual results.
- Known limitations and the next smallest milestone.

## 11. Single-Executable Portable Distribution (Mandatory)

RustBoard must be distributed initially as **one portable Windows executable**, not as a traditional installer. The user wants to download/copy `RustBoard.exe` and run it directly.

- Primary release artifact: `RustBoard.exe`.
- Do not create or require Inno Setup, NSIS, WiX, MSI, an installation wizard, or a separate setup executable.
- Do not require users to install Rust, Cargo, MSYS2, GCC, MSVC, Visual Studio Build Tools, or other developer tools. Those tools are build-time requirements only.
- Do not require an internet connection to launch or use the released executable.
- Store user settings and metadata outside the executable, under an appropriate per-user local application-data/configuration directory (for example `%LOCALAPPDATA%\RustBoard`). The executable must not attempt to modify its own installation/download directory for normal settings.
- Do not delete user settings or imported audio files when the executable is moved or replaced. Audio remains at the user-selected original paths unless the user explicitly chooses otherwise.
- Prefer static linking for non-system runtime dependencies when supported and compatible. For the GNU target, inspect the final PE imports/runtime dependencies and verify whether MinGW runtime DLLs are required.
- The final release folder should contain only `RustBoard.exe` for normal application launch. Windows system DLLs supplied by supported Windows 10/11 versions are acceptable; extra third-party DLLs beside the executable are not acceptable for the one-file release goal.
- If a required dependency cannot be linked or packaged into a genuinely single-file executable without breaking compatibility or licensing, do not silently ship a multi-file folder. Report the exact dependency and explain the trade-off before changing the distribution requirement.
- Verify the executable on a clean Windows 10 x64 and Windows 11 x64 environment that does not have the development toolchain installed.
- Document that this is a **portable executable**, not a conventional Windows installation. A shortcut may be created manually by the user; do not create system-wide registry entries or services.

### Release Verification

Before declaring the single-file release complete:

1. Build with `cargo build --release --target x86_64-pc-windows-gnu`.
2. Inspect the executable's PE imports and runtime dependencies using an appropriate dependency inspection tool.
3. Confirm no non-system DLL needs to sit beside `RustBoard.exe`.
4. Copy only `RustBoard.exe` to a clean test location and launch it.
5. Test launch and core soundboard features offline on Windows 10 x64 and Windows 11 x64.
6. Report the exact artifact path, file size, target triple, and actual test results.

## 12. Communication Style

- Communicate with the user in Indonesian unless asked otherwise.
- Explain technical decisions in practical language suitable for a Rust beginner.
- Be direct about failures, uncertainty, and untested behavior.
- Do not invent command output, test results, crate APIs, or completed functionality.
- Ask only when an ambiguity blocks safe progress; otherwise choose a conservative, reversible default and state the assumption.

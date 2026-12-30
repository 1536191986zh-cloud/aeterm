# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.1] - 2026-12-30

### Fixed
- Coordinated Windows IME ownership between the terminal and egui text inputs (Find, Command Palette, New Workspace, inline rename) so `egui-winit` no longer disables IME when focus returns to the terminal.
- Filtered synthetic key presses and `VK_PROCESSKEY` (`NamedKey::Process`), blocked terminal shortcuts and PTY key leaks during active IME composition, auto-cleared selection and scrolled to bottom on preedit/commit, and cancelled composition on tab/workspace switch or window blur.

### Improved
- Debounced Win32 `set_ime_cursor_area` calls and expanded the cursor area width to cover active preedit columns.
- Enhanced inline preedit rendering with accurate East Asian / CJK display widths, caret and active-clause highlight (`cursor_range`), right-edge auto-wrap with viewport clamping, hidden underlying terminal cursor while composing, and visibility even in TUI apps that hide the hardware cursor.

## [1.0.0] - 2026-12-30

### Added
- Native GPU-accelerated terminal rendering pipeline built with `wgpu`, custom WGSL shaders, and `cosmic-text` / `swash` glyph atlas (with monospace → Nerd Font → CJK → Emoji fallback and pixel-aligned geometric box drawing).
- Native Win32 ConPTY session management with `SessionProvider` abstraction and automatic discovery for PowerShell 7, Windows PowerShell, CMD, Git Bash, and WSL distros.
- Windows 11 DWM Mica Alt / Mica / Acrylic backdrop materials and borderless window chrome with custom caption controls.
- Full-height resizable workspace sidebar with tree-connected terminal lists, quick actions, and live inline renaming.
- Aligned topbar pill tab strip with horizontal scrolling, drag-to-reorder, duplicate/close-others/close-right context menus, and `exit 0` auto-close.
- MRU `Ctrl+Tab` / `Ctrl+Shift+Tab` terminal switcher overlay (`Release Ctrl` to confirm) plus `Ctrl+1..9` direct tab jump.
- Linear/Obsidian modern dark UI theme as default, alongside Windows Charcoal, Campbell, One Half Dark, and Windows Light presets.
- Centered Settings modal (`Ctrl+,`) with dimmed backdrop scrim, custom Toggle / Slider / Segmented controls, live font preview, and floating capsules for scroll-to-bottom, zoom, toast, and resize dimensions.
- Command Palette (`F2` / `Ctrl+Shift+P`), terminal Find bar (`Ctrl+Shift+F`), smart selection & clipboard copy (`Ctrl+C`, `Ctrl+Shift+C`, `Ctrl+Insert`, `Shift+Insert`, `copy_on_select`, Alt block selection, Shift bypass in TUI mouse mode, edge auto-scroll, OSC 52).
- `Ctrl+Hover` / `Ctrl+Click` detection and opening for HTTP(S) URLs and existing local file/directory paths.
- Simplified Chinese & English (`auto` / `zh_cn` / `en_us`) bilingual UI with Windows UI language auto-detection and instant hot-switch persistence.
- Chinese IME candidate popup anchoring (`window.set_ime_cursor_area`) and preedit overlay rendering.
- TOML configuration hot-reload (portable `config.toml` next to executable takes priority over `%APPDATA%\aeterm\config.toml`) and atomic JSON v2 workspace/tab snapshot persistence (with automatic migration from legacy v1 split-node snapshots).
- `--smoke-test`, `--demo-sample`, `--demo-lang`, `--demo-theme`, `--demo-overlay`, and `--dump-frame` verification CLI flags.

<div align="center">

<img src="crates/app/assets/aeterm-icon.png" width="84" height="84" alt="aeterm icon" />

# aeterm

**A lightweight, GPU-accelerated native terminal for Windows 11**

Built with pure Rust (`winit` · `wgpu` · `egui` · `cosmic-text` · `alacritty_terminal` · Win32 ConPTY)

[English](README.md) | [简体中文](README.zh-CN.md)

[![CI](https://github.com/1536191986zh-cloud/aeterm/actions/workflows/ci.yml/badge.svg)](https://github.com/1536191986zh-cloud/aeterm/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/1536191986zh-cloud/aeterm?include_prereleases)](https://github.com/1536191986zh-cloud/aeterm/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-6E7BF2.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4.svg)](https://www.microsoft.com/windows/windows-11)

![aeterm Obsidian Main Interface](docs/screenshots/main-obsidian.png)

</div>

---

## Features

- **GPU-Accelerated Rendering** — Custom `wgpu` + WGSL instanced terminal pipeline paired with a `cosmic-text` / `swash` glyph atlas (monospace → Nerd Font → CJK → Emoji fallback) and pixel-aligned geometric box drawing (`U+2500..=U+259F`).
- **Modern Layered Dark UI** — Linear/Cursor-inspired **Obsidian** default theme (plus Windows Charcoal, Campbell, One Half Dark, and Windows Light) with Windows 11 DWM Mica Alt / Mica / Acrylic backdrops and zero-clutter floating capsules instead of a fixed bottom status bar.
- **Workspaces & MRU Multi-Tab Workflow** — Full-height resizable workspace sidebar with tree-connected terminal lists, scrollable pill tab strip with drag-to-reorder, `exit 0` auto-close, tab context menus, and a **`Ctrl+Tab` MRU switcher overlay** (release `Ctrl` to confirm).
- **Agent CLI Session Titles & Hook Integration (`agy` & `Codex`)** — Automatically syncs live session titles and run states for Antigravity (`agy`) and Codex across the sidebar, top bar, and tab switcher (disabling manual tab rename while an Agent Session is active), with optional one-click Hook installation and outdated-path detection in **Settings → Behavior** (zero-config fallback when hooks are not installed).
- **Centered Settings Modal & Command Palette** — Non-reflowing Settings dialog (`Ctrl+,`) with dimmed backdrop scrim, custom Toggle / Slider / Segmented controls, live font preview, and a fast Command Palette (`F2` / `Ctrl+Shift+P`).
- **Smart Selection, Clipboard & Links** — Accurate drag/double/triple-click selection, `Alt` block selection, `Shift` bypass in TUI mouse-reporting apps, edge auto-scroll, optional `copy_on_select`, retry-backed clipboard writes (including OSC 52), and `Ctrl+Click` opening for HTTP(S) URLs and local file/directory paths.
- **CJK, IME & Bilingual UI** — Anchored Chinese IME candidate popup, in-place preedit rendering, and built-in **English / 简体中文** UI switching (`auto` Windows system detection, instant hot-switch persisted to `config.toml`).
- **Native Win32 ConPTY & Automatic Shell Discovery** — Detects PowerShell 7, Windows PowerShell, CMD, Git Bash, and installed WSL distributions out of the box.
- **TOML Hot-Reload & Portable Mode** — Live config reload with debounce and atomic JSON v2 workspace/tab snapshot restoration.

## Screenshots

| Settings Modal (`Ctrl+,`) | Simplified Chinese UI (`简体中文`) |
| :---: | :---: |
| ![Settings Modal](docs/screenshots/settings-modal.png) | ![Simplified Chinese UI](docs/screenshots/zh-cn.png) |

## Installation

### Download Release (Recommended)

1. Download `aeterm-v*-windows-x64.zip` from [GitHub Releases](https://github.com/1536191986zh-cloud/aeterm/releases).
2. Extract it anywhere and run `aeterm.exe`.
3. *(Optional)* Verify integrity using `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash .\aeterm-*-windows-x64.zip -Algorithm SHA256
   ```

> **Portable Mode:** Place a `config.toml` (or `aeterm.toml`) next to `aeterm.exe` to store both configuration and `state\snapshot.json` in that folder. Otherwise, `aeterm` uses `%APPDATA%\aeterm\config.toml`.

### Build from Source

`aeterm` builds cleanly with the self-contained **`x86_64-pc-windows-gnullvm`** target (no Visual Studio Build Tools or MinGW install required) as well as standard **`x86_64-pc-windows-msvc`**:

```powershell
# Self-contained gnullvm setup (first time only)
rustup target add x86_64-pc-windows-gnullvm
rustup component add rust-mingw --target x86_64-pc-windows-gnullvm

# Run unit tests (includes live ConPTY integration test)
cargo test --workspace --target x86_64-pc-windows-gnullvm

# Launch
cargo run -p aeterm --target x86_64-pc-windows-gnullvm

# Release build
cargo build --release -p aeterm --target x86_64-pc-windows-gnullvm
```

If you already have Visual Studio C++ Build Tools installed, simply omit `--target x86_64-pc-windows-gnullvm`.

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+N` | New workspace (with native folder picker) |
| `Ctrl+Shift+T` | New terminal tab (inherits current directory) |
| `Ctrl+Shift+W` | Close current terminal tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | MRU terminal switcher (release `Ctrl` to confirm) |
| `Ctrl+1..9` | Jump to tab by index |
| `Ctrl+C` / `Ctrl+Shift+C` / `Ctrl+Insert` | Smart copy (copies if text is selected, otherwise sends `SIGINT`) |
| `Ctrl+V` / `Ctrl+Shift+V` / `Shift+Insert` | Paste |
| `Shift+Drag` | Bypass TUI mouse reporting to select locally |
| `Shift+Wheel` | Bypass TUI / Alternate Screen to scroll local scrollback |
| `Shift+PageUp / PageDown / Home / End` | Scroll local terminal history |
| `Alt+Drag` | Rectangular block selection |
| `Ctrl+Click` | Open URL or reveal/open local path |
| `Shift+Enter` | Send CSI u newline (`\x1b[13;2u`) for CLI agents |
| `Ctrl+Shift+F` | Find in terminal (case-sensitive toggle, scrollback search) |
| `F2` / `Ctrl+Shift+P` | Open Command Palette |
| `Ctrl+,` | Open Settings modal |
| `Ctrl+B` | Toggle workspace sidebar |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` / `Ctrl+Wheel` | Zoom in / out / reset font size |

## Architecture

| Crate | Responsibility |
| --- | --- |
| `crates/term-core` | `SessionProvider`, Win32 ConPTY, shell discovery, `alacritty_terminal` wrapper, workspace/tab MRU model, link detection, TOML config & JSON snapshot |
| `crates/term-render` | `wgpu` instanced renderer, `cosmic-text`/`swash` glyph atlas, geometric box drawing |
| `crates/agent-watch` | Agent state machine, built-in CLI profiles (`codex`/`opencode`/`claude`/`agy`), OSC signal parser |
| `crates/app` | `winit` + `egui-wgpu` desktop shell, Win11 DWM backdrops, IME cursor anchoring, bilingual i18n |

## Roadmap

- **V0.1 (Current)** — Native GPU terminal, Win32 ConPTY, CJK/IME & bilingual UI, workspaces & MRU multi-tab workflow, Linear/Obsidian UI, smart clipboard & `Ctrl+Click` links, TOML hot-reload & snapshot recovery.
- **V0.2 (Planned)** — Live multi-layer CLI Agent status detection wired to PTY streams, Win11 native Toast notifications with jump-to-tab, non-intrusive OSC 133/9;9 shell integration, Git Worktree workspace derivation.
- **V0.3 (Planned)** — Quake global hotkey dropdown window & tray residency, parameterized command snippets (`{{var}}`), local CLI AI assist overlay.

## Contributing

Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## License

Licensed under the [MIT License](LICENSE) © 2026 [1536191986zh-cloud](https://github.com/1536191986zh-cloud).

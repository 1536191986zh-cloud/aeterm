# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.6] - 2026-12-31

### Improved
- Moved ConPTY VTE parsing and bounded 4 KB tail activity scanning off the UI thread (64 KB read buffer with coalesced `PtyBatchReady` wakeups, static `OnceLock` `RegexSet`s, idle-shell fast skip, and zero-alloc ANSI stripping), keeping 100% of Hook and OSC signals exact.
- Replaced full 16 MB glyph atlas GPU uploads with tight dirty-rect `write_texture` uploads, added an O(1) ASCII glyph cache, precomputed `ResolvedThemePalette` colors, generation-tracked reusable `RenderSnapshot` buffers, single-pass background/foreground cell bucketing, and single-pane quad caching.
- Eliminated unconditional 350 ms idle polling and redraws by moving Hook directory watching (`notify`) and Agent Session metadata polling to a background worker (`AgentBgWorker`) with exact silence-timeout deadlines.
- Accelerated cold startup and tab switching via asynchronous WSL shell discovery (`discover_local_shells` / `discover_wsl_shells`, staying synchronous when default or restored tabs require `wsl-*`), 500 ms debounced background snapshot persistence with guaranteed synchronous flush on exit, and `[profile.release]` Thin LTO (`opt-level = 3`, `lto = "thin"`, `codegen-units = 1`).

### Added
- Added reproducible release micro-benchmark example (`crates/app/examples/perf_bench.rs`) and architectural decision record `docs/adr/0002-async-pty-and-dirty-render-pipeline.md`.

## [1.0.5] - 2026-12-30

### Fixed
- Fixed truncated fractional touchpad and smooth wheel scrolling by adding a sub-line scroll remainder accumulator (`PixelDelta` scaled by cell height) with instant reset on direction reversal.
- Fixed wheel scrolling inside TUI and Agent CLI apps (`agy`, `codex`, `less`, etc.): enabled mouse-mode routing for `MOUSE_REPORT_CLICK` (1000), `MOUSE_DRAG` (1002), and `MOUSE_MOTION` (1003), reported actual hovered cell coordinates instead of `(0, 0)`, added SGR 1006 / UTF-8 1005 / legacy X10 encoding, and added `Alternate Scroll` (`ALT_SCREEN | ALTERNATE_SCROLL`) mapping to `ArrowUp` / `ArrowDown` respecting `APP_CURSOR`.
- Fixed right-edge overlay scrollbar conflict with the borderless window resize handle by shifting the scrollbar inward, scaling geometry by DPI, and prioritizing scrollbar grab on left-click before window edge resize.

### Added
- Added `Shift+Wheel` bypass to scroll local scrollback even when TUI mouse reporting or Alternate Screen is active (matching `Shift+Drag` selection).
- Added `Shift+PageUp`, `Shift+PageDown`, `Shift+Home`, and `Shift+End` local scrollback navigation shortcuts (plus `scroll_to_top()`).
- Added optional `wheel_scroll_lines` setting in `config.toml` (default `3`, backward-compatible).
- Documented `Scrollback` and `Alternate Screen` terminology in `GLOSSARY.md`.

### Improved
- Upgraded overlay scrollbar UX with higher resting visibility when history exists, active/hover width and opacity transitions, relative thumb dragging without jump, and click-to-jump continuous track dragging.

## [1.0.4] - 2026-12-30

### Added
- Live authoritative Agent Session Title sync for both Antigravity (`agy`) and Codex via zero-dependency, mtime-cached local metadata readers (`annotations/<id>.pbtxt` and `session_index.jsonl`), with safe single-pane CWD fallback when Hooks are not installed.
- Codex lifecycle Hook support (`--codex-hook` headless CLI entrypoint, UTF-8 BOM tolerance, PowerShell-safe command formatting, and event mapping for `SessionStart`, `UserPromptSubmit`, `PermissionRequest`, and `Stop`) alongside `agy`.
- Upgraded Settings → Behavior into **Agent Session Integrations**, managing `Antigravity (agy)` and `Codex` Hooks independently with safe merge install/uninstall (preserving unrelated hooks) and outdated `aeterm.exe` path detection (`Update Path`).
- Added full-title hover tooltips on sidebar terminal cards and topbar tabs.
- Added `GLOSSARY.md` and `docs/adr/0001-agent-session-title-binding.md`.

### Improved
- Disabled manual tab renaming while an Agent Session is active so the tab title stays driven by the Agent Session Title across sidebar, topbar, and switcher; any prior shell Custom Title is preserved underneath and restored when exiting back to the shell.
- Prevented stale dead Agent Session titles from being persisted across restarts in `snapshot.json`, and stopped `suggested_title()` from shadowing live OSC titles before a session or prompt title exists.

## [1.0.3] - 2026-12-30

### Fixed
- Prevented `egui` keyboard focus navigation (`Tab` / arrow keys in `agy /...` completion or clicking sidebar/topbar controls) from hijacking terminal keyboard and IME input by gating keyboard/IME event forwarding to active egui keyboard surfaces and surrendering stray non-TextEdit focus.

### Improved
- Unified inline rename UX across workspace headers, sidebar terminal cards, and topbar tabs: one-shot initial focus with automatic select-all, auto-save on blur/click-outside or `Enter`, cancel on `Esc` (checked before `lost_focus`), empty tab title resets to auto-title while empty workspace preserves original name, and clicking outside no longer starts a stray terminal selection.

### Added
- Designed and integrated the geometric `A>` Obsidian brand icon (`assets/aeterm.svg`, multi-resolution `crates/app/assets/aeterm.ico` covering 16–256px, `crates/app/assets/aeterm-icon.png`), pure-Rust Windows PE `.rsrc` icon embedding in `crates/app/build.rs` (compatible with both `gnullvm` and `msvc`, zero external tools or crates), runtime `winit` window/taskbar icon loading, matching sidebar vector logo, and README header showcase.

## [1.0.2] - 2026-12-30

### Added
- Multi-workspace collapsible sidebar navigation with persisted fold state (`snapshot.json` v2 backward-compatible), direct cross-workspace tab jumping, per-workspace `+` new terminal button (right-click to choose shell), and intra-workspace drag-to-reorder.
- Automatic terminal title detection (`PaneActivityAnalyzer` in `aeterm-agent-watch`) that recognizes CLI agents (`agy`, `claude`, `codex`, `opencode`), locks the first meaningful task prompt (stripping slash-command prefixes and skipping short confirmations), deduplicates identical titles within a workspace (`#2`, `#3`), and supports resetting back to auto-title from the context menu.
- Live status dots (breathing running indicator, waiting-for-approval amber highlight, unread completion green indicator, error/exited state) synchronized across sidebar cards, topbar tabs, and the `Ctrl+Tab` switcher.
- Optional one-click Antigravity (`agy`) Lifecycle Hook integration (`--agy-hook` headless CLI entrypoint + Settings → Behavior install/uninstall button) that safely manages only the `aeterm-status` entry in `~/.gemini/config/hooks.json` without overwriting other hooks, while keeping zero-config detection active by default.

### Improved
- Replaced sidebar tree lines and fixed 18-character truncation with non-overlapping two-line terminal cards and pixel-width adaptive text truncation for CJK and Latin text.
- Simplified the sidebar header (removed duplicate New Workspace button) and replaced the two-row footer with a sleek single-row 3-icon toolbar (New Workspace, Command Palette `>_`, Settings).
- Synced OSC terminal titles across all workspaces instead of only the active workspace, and extended the OSC scanner to forward `9` / `99` / `777;notify` / `133` agent signals.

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

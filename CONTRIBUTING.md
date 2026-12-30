# Contributing to aeterm

Thank you for your interest in contributing to **aeterm**!

## Prerequisites

- **Windows 11** (Windows 10+ may work for ConPTY, though DWM Mica/Acrylic backdrops target Windows 11).
- **Rust** (stable toolchain via [rustup](https://rustup.rs/)).
- Either:
  - `x86_64-pc-windows-gnullvm` (self-contained UCRT + `rust-lld`, no MSVC/MinGW install required):
    ```powershell
    rustup target add x86_64-pc-windows-gnullvm
    rustup component add rust-mingw --target x86_64-pc-windows-gnullvm
    ```
  - Or standard `x86_64-pc-windows-msvc` (with Visual Studio Build Tools).

## Repository Layout

| Crate | Purpose |
| --- | --- |
| `crates/term-core` | `SessionProvider`, Win32 ConPTY, shell discovery, `alacritty_terminal` wrapper, workspace/tab MRU model, link detection, TOML config & JSON snapshot persistence |
| `crates/term-render` | `wgpu` instanced terminal renderer, `cosmic-text`/`swash` glyph atlas, geometric box-drawing primitives |
| `crates/agent-watch` | Agent state machine, built-in CLI profiles, and OSC signal parsers |
| `crates/app` | `winit` event loop, `egui-wgpu` chrome, Win11 DWM backdrop, IME bridge, and bilingual i18n |

## Local Verification

Before opening a pull request, run:

```powershell
# Using gnullvm target (omit --target if using default msvc)
cargo check --workspace --all-targets --target x86_64-pc-windows-gnullvm
cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnullvm -- -D warnings
cargo test --workspace --target x86_64-pc-windows-gnullvm

# Headless smoke test (verifies window, GPU pipeline, fonts, and ConPTY)
cargo run -p aeterm --target x86_64-pc-windows-gnullvm -- --smoke-test --demo-sample
```

For UI changes, you can export deterministic, privacy-safe PNG screenshots:

```powershell
cargo run -p aeterm --target x86_64-pc-windows-gnullvm -- --smoke-test --demo-sample --dump-frame out.png
```

## Guidelines

- Keep changes focused and minimal; avoid touching unrelated code.
- Use neutral placeholder paths (such as `C:\Projects\aeterm`) in tests and demo output — never commit personal usernames or local machine paths.
- Follow Conventional Commits style (`feat(scope): ...`, `fix(scope): ...`, `docs(scope): ...`, `refactor(scope): ...`).
- Add unit tests for bug fixes and new core behavior in `term-core`, `term-render`, `agent-watch`, or headless `ui.rs` tests.

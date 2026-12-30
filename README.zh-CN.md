<div align="center">

<img src="crates/app/assets/aeterm-icon.png" width="84" height="84" alt="aeterm icon" />

# aeterm

**面向 Windows 11 的轻量原生 GPU 终端工作台**

纯 Rust 构建（`winit` · `wgpu` · `egui` · `cosmic-text` · `alacritty_terminal` · Win32 ConPTY）

[English](README.md) | [简体中文](README.zh-CN.md)

[![CI](https://github.com/1536191986zh-cloud/aeterm/actions/workflows/ci.yml/badge.svg)](https://github.com/1536191986zh-cloud/aeterm/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/1536191986zh-cloud/aeterm?include_prereleases)](https://github.com/1536191986zh-cloud/aeterm/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-6E7BF2.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4.svg)](https://www.microsoft.com/windows/windows-11)

![aeterm Obsidian 主界面](docs/screenshots/main-obsidian.png)

</div>

---

## 核心特性

- **GPU 加速渲染** — 自定义 `wgpu` + WGSL 实例化管线搭配 `cosmic-text` / `swash` 字形图集（等宽 → Nerd Font → CJK → Emoji 多级回退）与像素对齐的几何线条绘制（`U+2500..=U+259F`）。
- **现代暗黑极简界面** — Linear / Cursor 风格的 **Obsidian** 默认主题（另内置 Windows Charcoal、Campbell、One Half Dark、Windows Light），原生 Windows 11 DWM Mica Alt / Mica / Acrylic 材质；取消传统底部状态栏，改用按需浮现的悬浮胶囊。
- **工作区与 MRU 多终端标签** — 左侧通顶可拖拽调宽工作区侧边栏（树状连接显示当前工作区终端列表），顶部对齐的胶囊标签栏支持横向滚动、拖拽重排、右键菜单与 `exit 0` 自动关闭，并提供 **`Ctrl+Tab` MRU 切换卡片**（松开 `Ctrl` 确认）。
- **Agent CLI 会话标题与状态集成（`agy` 与 `Codex`）** — 进入 `agy` 或 `Codex` 会话后自动在左侧边栏、顶部标签与切换器中实时同步真实会话标题与运行状态（会话期间禁止手动重命名，退出回到 Shell 后自动恢复）；支持在 **设置 → 行为** 中一键安装/更新/卸载 Hook 并检测过期 `aeterm.exe` 路径（未安装时安全降级）。
- **居中设置模态窗与命令面板** — 不挤压重排终端的居中设置中心（`Ctrl+,`），带暗化遮罩、自定义 Toggle 开关 / 进度滑块 / 分段控件与实时字体预览；命令面板（`F2` / `Ctrl+Shift+P`）快速直达常用操作。
- **智能选区、剪贴板与链接点击** — 精确拖选/双三击、`Alt` 矩形块选区、TUI 鼠标模式下 `Shift` 绕过本地选区、边缘自动滚动、可选选中即复制（`copy_on_select`）、带重试的剪贴板写入（含 OSC 52），以及 `Ctrl+左键` 打开 HTTP(S) URL 与本机文件/目录路径。
- **中文 IME 锚定与中英文双语 UI** — 输入法候选框精准锚定光标单元格，支持预编辑叠加渲染；界面支持**跟随系统 / 简体中文 / English** 切换，热生效并自动持久化。
- **Win32 ConPTY 与 Shell 自动探测** — 开箱自动识别 PowerShell 7、Windows PowerShell、CMD、Git Bash 与已安装的 WSL 发行版。
- **TOML 热重载与绿色便携模式** — 修改配置保存即生效；原子 JSON v2 快照恢复工作区与标签页（兼容自动迁移旧版 v1 分屏快照）。

## 界面预览

| 设置模态窗（`Ctrl+,`） | 简体中文界面 |
| :---: | :---: |
| ![设置模态窗](docs/screenshots/settings-modal.png) | ![简体中文界面](docs/screenshots/zh-cn.png) |

## 安装与使用

### 下载 Release 便携包（推荐）

1. 前往 [GitHub Releases](https://github.com/1536191986zh-cloud/aeterm/releases) 下载 `aeterm-v*-windows-x64.zip`。
2. 解压至任意目录，双击运行 `aeterm.exe`。
3. *（可选）* 使用 `SHA256SUMS.txt` 校验完整性：
   ```powershell
   Get-FileHash .\aeterm-*-windows-x64.zip -Algorithm SHA256
   ```

> **绿色便携模式**：在 `aeterm.exe` 同目录放置 `config.toml`（或 `aeterm.toml`），配置与 `state\snapshot.json` 将直接读写该目录；否则默认使用 `%APPDATA%\aeterm\config.toml`。

### 从源码构建

支持纯 Rust 自包含 **`x86_64-pc-windows-gnullvm`** 工具链（无需安装 MSVC / Visual Studio Build Tools 或 MinGW），也兼容标准 **`x86_64-pc-windows-msvc`**：

```powershell
# 首次使用 gnullvm 目标需安装自包含链接库
rustup target add x86_64-pc-windows-gnullvm
rustup component add rust-mingw --target x86_64-pc-windows-gnullvm

# 运行单元测试（含真实 ConPTY 集成测试）
cargo test --workspace --target x86_64-pc-windows-gnullvm

# 编译并启动
cargo run -p aeterm --target x86_64-pc-windows-gnullvm

# 构建 Release 版本
cargo build --release -p aeterm --target x86_64-pc-windows-gnullvm
```

若本机已安装 Visual Studio C++ Build Tools，去掉 `--target x86_64-pc-windows-gnullvm` 即可。

## 快捷键速查

| 快捷键 | 功能 |
| --- | --- |
| `Ctrl+Shift+N` | 新建工作区（支持原生目录选择器） |
| `Ctrl+Shift+T` | 新建终端标签页（沿用当前目录） |
| `Ctrl+Shift+W` | 关闭当前终端标签页 |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | 按最近使用（MRU）顺序切换终端（松开 `Ctrl` 确认） |
| `Ctrl+1..9` | 按序号直达终端标签页 |
| `Ctrl+C` / `Ctrl+Shift+C` / `Ctrl+Insert` | 智能复制（有选区复制，否则发送 `SIGINT`） |
| `Ctrl+V` / `Ctrl+Shift+V` / `Shift+Insert` | 粘贴 |
| `Shift+拖拽` | 在 TUI 鼠标上报模式下强制本地选区 |
| `Shift+滚轮` | 绕过 TUI / 备用屏幕，直接滚动终端本地历史 |
| `Shift+PageUp / PageDown / Home / End` | 本地翻页或直达历史顶部 / 底部 |
| `Alt+拖拽` | 矩形块选区 |
| `Ctrl+左键` | 打开链接或在资源管理器中定位/打开本地路径 |
| `Shift+Enter` | 发送 CSI u 换行（`\x1b[13;2u`，适配 CLI Agent） |
| `Ctrl+Shift+F` | 终端内查找（支持区分大小写与滚动历史搜索） |
| `F2` / `Ctrl+Shift+P` | 打开命令面板 |
| `Ctrl+,` | 打开设置模态窗 |
| `Ctrl+B` | 折叠/展开工作区侧边栏 |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` / `Ctrl+滚轮` | 放大 / 缩小 / 重置字号 |

## 架构概览

| Crate | 职责 |
| --- | --- |
| `crates/term-core` | `SessionProvider`、Win32 ConPTY、Shell 自动发现、`alacritty_terminal` 封装、工作区/标签 MRU 模型、链接检测、TOML 配置与 JSON 快照 |
| `crates/term-render` | `wgpu` 实例化渲染管线、`cosmic-text`/`swash` 字形图集、几何线条绘制 |
| `crates/agent-watch` | Agent 状态机、内置 CLI Profile（`codex`/`opencode`/`claude`/`agy`）与 OSC 信号解析 |
| `crates/app` | `winit` + `egui-wgpu` 桌面壳层、Win11 DWM 材质、中文 IME 锚定与双语 i18n |

## 路线图

- **V0.1（当前）** — 原生 GPU 终端、Win32 ConPTY、中文 IME 与双语界面、工作区与 MRU 多终端标签、Linear/Obsidian 视觉体系、智能剪贴板与 `Ctrl+左键` 链接打开、TOML 热重载与快照恢复。
- **V0.2（规划中）** — 多层 CLI Agent 实时状态检测接入 PTY 输出流、Win11 原生 Toast 通知跳转、无侵入 OSC 133/9;9 Shell Integration、Git Worktree 一键派生隔离工作区。
- **V0.3（规划中）** — Quake 全局热键下拉窗与托盘驻留、`{{变量}}` 参数化命令片段、本机 CLI 非交互 AI 辅助浮层。

## 参与贡献

欢迎提交 Issue 与 Pull Request！详见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 开源协议

基于 [MIT License](LICENSE) 开源 © 2026 [1536191986zh-cloud](https://github.com/1536191986zh-cloud)。

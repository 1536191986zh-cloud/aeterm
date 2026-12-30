# aeterm

面向 **Windows 11** 的轻量原生 GPU **AI / 多 CLI Agent 工作台终端**，基于纯 Rust（`winit` + `wgpu` + `egui-wgpu` + `cosmic-text` + `alacritty_terminal` + Win32 ConPTY）构建。

详见完整设计文档：[DESIGN.md](DESIGN.md)。

## 里程碑概览

- **V0.1（当前）**：核心原生 GPU 终端、Win32 ConPTY、CJK/Nerd Font/Box Drawing 渲染、中文 IME 锚定、工作区侧边栏（展开显示多终端列表）、顶部可滚动/拖拽重排标签页、`Ctrl+Tab` MRU 终端切换卡片、Win11 Mica/Acrylic 无边框窗口、TOML 配置热重载与布局/滚动快照恢复。
- **V0.2（规划中）**：多层 Agent 状态感知（`codex` / `opencode` / `claude` / `agy`）、侧边栏状态灯与 Win11 Toast 跳转、OSC 133/9;9 无侵入 Shell Integration、Git Worktree 一键派生。
- **V0.3（规划中）**：Quake 全局热键下拉窗与托盘驻留、命令面板与 `{{变量}}` 快捷片段、本机 CLI 非交互 AI 辅助浮层。

## 架构概览

| Crate | 职责 |
| --- | --- |
| `crates/term-core` | `SessionProvider` 与 Win32 ConPTY、Shell 自动探测、`alacritty_terminal` 封装、工作区/标签页 MRU 模型、TOML 配置与 JSON 快照 |
| `crates/term-render` | `wgpu` 实例化终端渲染管线、`cosmic-text`/`swash` 字形图集与多级字体回退、Box Drawing 矢量绘制 |
| `crates/agent-watch` | Agent 状态机、内置 Profile（`codex`/`opencode`/`claude`/`agy`）与 OSC 信号解析 |
| `crates/app` | `aeterm` 主程序：`winit` + `egui-wgpu` 工作台壳层、Win11 DWM Mica/Acrylic 与中文 IME 桥接 |

## 构建与运行

支持纯 Rust 自包含 `x86_64-pc-windows-gnullvm`（UCRT + `rust-lld`，无需额外安装 MinGW 或 Visual Studio Build Tools），也兼容标准 `x86_64-pc-windows-msvc` / 完整 MinGW `x86_64-pc-windows-gnu`：

```powershell
# 首次构建需安装 gnullvm target 及其自包含链接库
rustup target add x86_64-pc-windows-gnullvm
rustup component add rust-mingw --target x86_64-pc-windows-gnullvm

# 运行单元测试（含真实 ConPTY 集成测试）
cargo test --workspace --target x86_64-pc-windows-gnullvm

# 运行 Clippy 静态检查
cargo clippy --workspace --all-targets

# 编译并启动
cargo run -p aeterm --target x86_64-pc-windows-gnullvm

# 无交互启动自检（验证窗口、GPU、字体与 ConPTY 后自动退出）
cargo run -p aeterm --target x86_64-pc-windows-gnullvm -- --smoke-test
```

## 配置文件

- **绿色便携模式**：如果 `aeterm.exe` 同目录下存在 `config.toml` 或 `aeterm.toml`，优先加载该目录配置。
- **标准模式**：默认读写 `%APPDATA%\aeterm\config.toml`（首次启动自动生成），支持保存即热重载。
- **快照文件**：工作区布局与最近滚动日志自动保存至配置目录下的 `state\snapshot.json`。

## 默认快捷键

| 快捷键 | 功能 |
| --- | --- |
| `Ctrl+Shift+N` | 新建工作区（支持原生目录选择） |
| `Ctrl+Shift+T` | 新建终端标签页（沿用当前目录） |
| `Ctrl+Shift+W` | 关闭当前终端标签页 |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | 按最近使用（MRU）顺序快速切换终端（松开 `Ctrl` 确认） |
| `Ctrl+1..9` | 按序号直达终端标签页 |
| `Ctrl+C` / `Ctrl+Shift+C` / `Ctrl+Insert` | 智能复制（有选区复制，否则发 SIGINT） |
| `Ctrl+V` / `Ctrl+Shift+V` / `Shift+Insert` | 粘贴 |
| `Shift+Enter` | 发送 CSI u 换行（`\x1b[13;2u`，适配 CLI Agent） |
| `Ctrl+Shift+F` | 终端内查找（支持区分大小写与上下跳转） |
| `Ctrl+Shift+P` / `F2` | 打开命令面板 |
| `Ctrl+,` | 打开外观与主题设置抽屉 |
| `Ctrl+B` | 折叠/展开工作区侧边栏 |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` / `Ctrl+滚轮` | 放大 / 缩小 / 重置字号 |

## License

MIT

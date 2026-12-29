# aeterm 设计文档

> 面向 **Windows 11** 的轻量原生 GPU **AI / 多 CLI Agent 工作台终端**。

## 1. 产品定位与核心目标

- **目标平台**：Windows 11（利用 `DwmSetWindowAttribute` 原生 Mica / Mica Alt / Acrylic 材质与圆角窗口，不背负 Win10 历史兼容包袱）。
- **核心卖点**：
  1. **轻量极速与原生体验**：纯 Rust 原生 GPU 渲染，低内存占用、秒启动、高帧率，重点保障中文 CJK、Nerd Font 与 Box Drawing 字符清晰度。
  2. **多会话与效率工作流**：左侧可折叠工作区/会话栏、顶部融合标题栏标签页、任意方向二叉树分屏、布局与滚动快照恢复、参数化命令片段、全局 Quake 下拉窗。
  3. **多 CLI Agent 编排 + 轻量 AI 辅助**：统一监控并发 Agent（`codex` / `opencode` / `claude` / `agy` 等）的运行与等待审批状态，并按需复用本机已装 CLI 做报错解释与命令生成。
- **目标受众**：个人主力日用起步，保持架构边界清晰以便后续开源发布。

## 2. 技术架构

采用纯 Rust 多 Crate Cargo Workspace，完全兼容 `x86_64-pc-windows-gnu` 工具链（零 MSVC / VS Build Tools 依赖）：

```text
aeterm/
├── crates/
│   ├── term-core/     # 终端内核、Win32 ConPTY、SessionProvider、Shell 探测、布局树、配置与快照
│   ├── term-render/   # wgpu 实例化渲染管线、cosmic-text/swash 字形图集、Box Drawing 矢量绘制
│   ├── agent-watch/   # 多层 Agent 状态检测引擎、内置 Profile、OSC 信号解析与 CLI AI 适配器（V0.2/V0.3）
│   └── app/           # winit 事件循环、egui-wgpu 工作台壳层、Win11 DWM、中文 IME 桥接
```

### 关键选型说明

| 层级 | 选型 | 原因 |
| --- | --- | --- |
| 窗口与事件循环 | `winit 0.30.13` | 底层掌控 Win32 窗口消息、IME 坐标与多窗口 Quake 能力 |
| GPU 渲染 | `wgpu 30`（自定义 WGSL 实例化管线） | 与 `egui-wgpu 0.38.1` 版本严格对齐，高帧率渲染终端网格 |
| 工作台壳层 | `egui 0.38.1` + `egui-wgpu` + `egui-winit` | 与终端共享同一 `wgpu` 设备与透明表面，快速迭代侧边栏/标签/弹窗 |
| 字体与回退 | `cosmic-text 0.19.0` + `swash` | 纯 Rust 排版与光栅化，无 COM/MSVC 痛点，支持等宽 → Nerd Font → CJK → Emoji 回退 |
| 线条图形 | 几何矢量图元（`box_drawing.rs`） | TUI 边框（`U+2500..=U+259F`）像素对齐、不断线 |
| 终端状态机 | `alacritty_terminal 0.26.0` | 成熟 VT/ANSI/256 色/真彩色/鼠标/括号粘贴/滚动历史实现 |
| PTY 层 | `SessionProvider` + Win32 `ConPTY`（`windows-sys 0.59`） | 隔离本地进程与未来后台常驻守护进程（Daemon）保活演进 |
| 配置与持久化 | `TOML`（热重载）+ `JSON` 快照 | 人类可读、绿色便携优先，无 SQLite 负担 |

### 关键架构约束

1. **ConPTY 关闭顺序**：`CreatePseudoConsole` 返回后立即关闭从端管道句柄（`pty_in_read`、`pty_out_write`），确保子进程退出时读线程能收到 EOF 而不会挂死。
2. **终端查询响应**：必须将 `alacritty_terminal::event::Event::PtyWrite` 实时回写到 ConPTY 输入端，避免 PowerShell / TUI Agent 因 DSR（`\x1b[6n`）等查询超时卡住。
3. **输入路由与中文 IME**：
   - 先处理全局快捷键，再分发给 `egui-winit`。
   - 当焦点位于终端窗格时，拦截 `Ime::Preedit/Commit` 并通过 `window.set_ime_cursor_area(...)` 将输入法候选框精准锚定到当前光标单元格。
   - 当焦点位于 `egui` 输入框时，交由 `egui-winit` 正常接收中文 IME。
4. **渐进式会话恢复**：V0.1 保存工作区/标签/分屏/CWD/最近滚动日志快照，重启后恢复布局并注入暗色预览行；`SessionProvider` 抽象为后续演进后台常驻守护进程留好接口边界。

## 3. Agent 工作台与轻量 AI 能力（V0.2 / V0.3）

- **工作区模型**：每个工作区绑定项目根目录，汇总下属窗格 Agent 状态；V0.2 支持一键基于 **Git Worktree** 派生隔离工作区并行跑多个 Agent，非 Git 目录同样可用。
- **多层状态感知**：优先识别 OSC 9 / 99 / 777 / 133 与前台进程状态，辅以可配置正则/关键词与输出静默超时规则；内置 `codex`、`opencode`、`claude`、`agy` 预设 Profile。
- **Shell Integration**：V0.2 通过启动参数/环境变量无侵入注入 OSC 133（命令起止/退出码）与 OSC 9;9（CWD 同步）钩子，不改写用户 `$PROFILE` / `.bashrc`，支持按 Shell 关闭。
- **分层通知**：侧边栏实时状态灯 + 未读徽标 + 窗口后台失焦时弹 Win11 原生 Toast 通知并支持点击跳转对应窗格。
- **本机 CLI AI 浮层**：V0.3 自动探测本机已装 CLI（`codex` / `opencode` / `claude`），非交互单轮调用时自动附带 `cwd`、Shell 类型与选中文本（或最近 50 行输出），在 `egui` 浮层流式展示，提供「填入终端（不自动回车）」「复制」「继续追问」。

## 4. 配置与持久化

- **配置文件定位**（便携模式优先）：
  1. 若可执行文件同目录存在 `config.toml` 或 `aeterm.toml`，优先使用该目录。
  2. 否则使用 `%APPDATA%\aeterm\config.toml`。
- **热重载**：通过 `notify` 监听配置文件变化（约 150ms 防抖），无需重启即时应用主题、字体、透明度与背景材质。
- **快照文件**：`state/snapshot.json` 采用临时文件写入 + 原子重命名，避免异常退出损坏。

## 5. 三阶段里程碑

### V0.1 核心原生终端（当前实现）
- [x] Cargo Workspace 多 Crate 脚手架与设计文档
- [ ] `term-core`：Win32 ConPTY、`SessionProvider`、Shell 自动发现、VT 状态机、二叉树布局、TOML 热重载、快照持久化
- [ ] `agent-watch`：状态枚举、内置 Agent Profile 与 OSC 9/9;9/99/133 解析基础
- [ ] `term-render`：`wgpu` 实例化管线、`cosmic-text` 多级回退字形图集、Box Drawing 矢量绘制
- [ ] `app`：`winit` + `egui-wgpu` 无边框融合标签栏、工作区侧边栏、二叉树分屏拖拽、Win11 Mica/Acrylic、中文 IME 锚定、`--smoke-test` 自检

### V0.2 Agent 工作台核心
- 多层 Agent 状态检测接入 PTY 输出流与实时状态灯
- Win11 原生 Toast 通知与点击跳转窗格
- OSC 133 / OSC 9;9 自动无侵入 Shell Integration 注入
- Git Worktree 一键派生隔离工作区

### V0.3 效率与 AI 辅助
- Quake 全局热键下拉窗与托盘驻留
- 命令面板与 `{{变量}}` 参数化命令片段
- 本机 CLI 非交互 AI 浮层（报错解释 / 命令生成）

## 6. 重点关注的技术风险

- **Windows 中文 IME 与双管线输入分发**：需持续实测搜狗/微软拼音在终端窗格与 `egui` 输入框之间切换时的预编辑文本、退格与候选取景框位置。
- **透明表面与 DWM 材质兼容性**：不同显卡驱动对 `surface.get_capabilities(&adapter).alpha_modes` 支持不一，必须在创建 Surface 时动态探测 `PreMultiplied` / `PostMultiplied` 并安全回退。
- **`windows-gnu` 工具链兼容性**：保持纯 Rust 与 `windows-sys` 绑定，不引入强依赖 MSVC 静态库的 C++ 依赖。

use crate::bg_tasks::{AgentBgWorker, AgentMetadataUpdate, AgentPaneSyncEntry, SnapshotWriter};
use crate::i18n;
use crate::ime::{ImeOwner, TerminalImeState};
use crate::ui::{
    apply_egui_theme, configure_egui_fonts, draw_chrome, LaunchTabDraft, PaletteCmd, SettingsTab,
    TabDisplayMeta, TabSwitcherState, UiAction, UiFrameInput, UiState,
};
use crate::win11::apply_win11_backdrop;
use aeterm_agent_watch::{AgentState, PaneActivityAnalyzer};
use aeterm_core::snapshot::SingleWorkspaceSnapshot;
use aeterm_core::{
    agy_hook_status, agy_hooks_json_path, codex_hook_status, codex_hooks_json_path,
    default_hook_events_dir, default_shell, discover_local_shells, discover_wsl_shells,
    encode_alternate_scroll, encode_key, encode_mouse_event, encode_paste, infer_workspace_name,
    install_agy_hook, install_codex_hook, load_snapshot, normalize_dir_key, sanitize_dir_path,
    save_snapshot, uninstall_agy_hook, uninstall_codex_hook, AgyHookEvent, AppConfig,
    ConfigManager, CursorShapeSnapshot, CursorStyleConfig, HookInstallStatus, HoveredLink,
    KeyInput, LanguageConfig, LaunchTabSpec, LinkTarget, LocalConPtyProvider, Modifiers, PaneId,
    PaneSnapshot, Rect, RenderSnapshot, ResolvedThemePalette, SearchMatch, SessionConfig,
    SessionEvent, SessionEventCallback, SessionId, SessionProvider, ShellKind, ShellProfile, Tab,
    TabId, TabSnapshot, TerminalSession, ThemeConfig, UiLocale, Workspace, WorkspaceId,
    WorkspaceSnapshot, AETERM_HOOK_DIR_ENV, AETERM_PANE_ID_ENV,
};
use aeterm_render::{PaneRenderInput, TerminalRenderer};
use alacritty_terminal::index::Side;
use alacritty_terminal::selection::SelectionType;
use alacritty_terminal::term::TermMode;
use anyhow::Result;
use arboard::Clipboard;
use egui_wgpu::wgpu::TextureFormat;
use egui_wgpu::{Renderer as EguiRenderer, RendererOptions, ScreenDescriptor};
use egui_winit::State as EguiWinitState;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{CursorIcon, Icon, ResizeDirection, Window, WindowAttributes, WindowId};

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/aeterm-icon.png");

const CURSOR_BLINK_INTERVAL: Duration = Duration::from_millis(530);
const MULTI_CLICK_WINDOW: Duration = Duration::from_millis(420);
const MULTI_CLICK_DIST: f32 = 6.0;
const AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(45);
const RUNNING_PULSE_INTERVAL: Duration = Duration::from_millis(120);
const SCROLLBAR_ACTIVE_WINDOW: Duration = Duration::from_millis(900);
const SNAPSHOT_DEBOUNCE_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, Default)]
pub struct LaunchOptions {
    pub smoke_test: bool,
    pub demo_sample: bool,
    pub dump_frame: Option<PathBuf>,
    pub demo_overlay: Option<String>,
    pub demo_theme: Option<String>,
    pub demo_lang: Option<String>,
}

#[derive(Debug)]
pub enum AppEvent {
    PtyBatchReady,
    PtyExited(SessionId, Option<i32>),
    PtyWakeup,
    HookEvents(Vec<AgyHookEvent>),
    AgentMetadataUpdates(Vec<AgentMetadataUpdate>),
    WslShellsDiscovered(Vec<ShellProfile>),
    ConfigReloaded(Box<AppConfig>),
    FolderPicked(Option<PathBuf>),
}

struct PaneRuntime {
    session_id: SessionId,
    shell_id: String,
    shell_name: String,
    shell_kind: ShellKind,
    terminal: Arc<TerminalSession>,
    activity: Arc<Mutex<PaneActivityAnalyzer>>,
    output_dirty: Arc<AtomicBool>,
    unread_attention: bool,
    last_state: AgentState,
    last_agent_active: bool,
    last_raw_osc_title: String,
    last_cols: usize,
    last_rows: usize,
    last_history_size: usize,
    last_display_offset: usize,
    exited: bool,
    cached_snapshot: RenderSnapshot,
    cached_snapshot_gen: u64,
    cached_snapshot_theme_ver: u64,
}

struct GpuState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: wgpu::SurfaceConfiguration,
    term_renderer: TerminalRenderer,
    egui_ctx: egui::Context,
    egui_state: EguiWinitState,
    egui_renderer: EguiRenderer,
    available_mono_fonts: Vec<String>,
}

#[derive(Clone, Copy)]
struct ActiveScrollbarDrag {
    pane_id: PaneId,
    track_top: f32,
    track_h: f32,
    thumb_h: f32,
    grab_offset_in_thumb: f32,
    history_size: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ScrollbarGeometry {
    track_top: f32,
    track_h: f32,
    thumb_y: f32,
    thumb_h: f32,
    hit_left: f32,
    hit_right: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WheelRoute {
    LocalScrollback(i32),
    MouseWheel { up: bool, steps: usize },
    AlternateScroll(i32),
}

struct LastClick {
    at: Instant,
    pos: (f32, f32),
    count: u8,
    pane_id: PaneId,
}

pub struct AetermApp {
    proxy: EventLoopProxy<AppEvent>,
    opts: LaunchOptions,
    smoke_frames: u32,
    started_at: Instant,
    config_manager: ConfigManager,
    config: AppConfig,
    shells: Vec<ShellProfile>,
    pty: Arc<LocalConPtyProvider>,
    workspaces: Vec<Workspace>,
    pending_restore_tabs: HashMap<WorkspaceId, (Vec<TabSnapshot>, usize)>,
    active_workspace: usize,
    panes: HashMap<PaneId, PaneRuntime>,
    session_to_pane: HashMap<SessionId, PaneId>,
    gpu: Option<GpuState>,
    ui_state: UiState,
    modifiers: ModifiersState,
    window_focused: bool,
    ime: TerminalImeState,
    last_term_viewport_phys: Rect,
    dragging_scrollbar: Option<ActiveScrollbarDrag>,
    hovered_scrollbar_pane: Option<PaneId>,
    scroll_accum_y: f32,
    last_scroll_activity_at: Option<Instant>,
    selecting_pane: Option<PaneId>,
    tui_mouse_pressed_pane: Option<(PaneId, u8)>,
    next_autoscroll_at: Option<Instant>,
    last_click: Option<LastClick>,
    cursor_pos_phys: (f32, f32),
    last_cursor_icon: CursorIcon,
    clipboard: Option<Clipboard>,
    base_font_size: f32,
    search_matches: Vec<SearchMatch>,
    search_active_idx: Option<usize>,
    search_version: u64,
    cursor_blink_visible: bool,
    next_cursor_toggle: Instant,
    next_running_pulse: Option<Instant>,
    egui_wants_pointer: bool,
    hovered_link: Option<HoveredLink>,
    initialized_viewport_once: bool,
    hook_events_dir: PathBuf,
    pty_wakeup_pending: Arc<AtomicBool>,
    resolved_palette: ResolvedThemePalette,
    theme_version: u64,
    agent_bg_worker: AgentBgWorker,
    last_synced_agents: Vec<AgentPaneSyncEntry>,
    snapshot_writer: SnapshotWriter,
    snapshot_dirty_since: Option<Instant>,
    agy_hook_status: HookInstallStatus,
    codex_hook_status: HookInstallStatus,
}

impl AetermApp {
    pub fn new(proxy: EventLoopProxy<AppEvent>, opts: LaunchOptions) -> Self {
        let (mut config_manager, mut config) = ConfigManager::load_or_create();
        if let Some(theme_name) = &opts.demo_theme {
            if let Some(preset) = ThemeConfig::by_name(theme_name) {
                config.appearance.theme = preset;
            }
        }
        if let Some(lang) = &opts.demo_lang {
            config.general.language = match lang.to_ascii_lowercase().as_str() {
                "zh" | "zh_cn" | "zh-cn" => LanguageConfig::ZhCn,
                "en" | "en_us" | "en-us" => LanguageConfig::EnUs,
                _ => LanguageConfig::Auto,
            };
        }
        let reload_proxy = proxy.clone();
        config_manager.start_watching(Arc::new(move |cfg| {
            let _ = reload_proxy.send_event(AppEvent::ConfigReloaded(Box::new(cfg)));
        }));
        let mut shells = discover_local_shells();
        let needs_sync_wsl = config
            .general
            .default_shell
            .as_deref()
            .is_some_and(|s| s.starts_with("wsl-"))
            || (!opts.smoke_test
                && !opts.demo_sample
                && config.general.restore_snapshot
                && load_snapshot(&config_manager.snapshot_path()).is_some_and(|snap| {
                    let target_active = snap
                        .active_workspace
                        .min(snap.workspaces.len().saturating_sub(1));
                    snap.workspaces.get(target_active).is_some_and(|ws| {
                        ws.profile
                            .default_shell
                            .as_deref()
                            .is_some_and(|s| s.starts_with("wsl-"))
                            || ws
                                .tabs
                                .iter()
                                .any(|t| t.pane.shell_id.starts_with("wsl-"))
                    })
                }));
        if needs_sync_wsl {
            shells.extend(discover_wsl_shells());
        } else if !opts.smoke_test {
            let wsl_proxy = proxy.clone();
            std::thread::Builder::new()
                .name("aeterm-wsl-discover".into())
                .spawn(move || {
                    let wsls = discover_wsl_shells();
                    if !wsls.is_empty() {
                        let _ = wsl_proxy.send_event(AppEvent::WslShellsDiscovered(wsls));
                    }
                })
                .ok();
        }
        let base_font_size = config.font.size;
        let resolved_palette = config.appearance.theme.resolved_palette();
        let mut ui_state = UiState::default();
        if let Some(overlay) = &opts.demo_overlay {
            match overlay.as_str() {
                "find" => {
                    ui_state.show_find = true;
                    ui_state.find_query = "aeterm".into();
                }
                "palette" => {
                    ui_state.show_palette = true;
                }
                "settings" => {
                    ui_state.show_settings = true;
                }
                "settings-behavior" => {
                    ui_state.show_settings = true;
                    ui_state.settings_tab = SettingsTab::Behavior;
                }
                "new-workspace" => {
                    ui_state.show_new_workspace = true;
                    ui_state.new_ws_focus_pending = true;
                    ui_state.new_ws_dir = std::env::current_dir()
                        .unwrap_or_else(|_| PathBuf::from("."))
                        .to_string_lossy()
                        .to_string();
                }
                _ => {}
            }
        }

        let hook_events_dir = default_hook_events_dir();
        let hook_proxy = proxy.clone();
        let meta_proxy = proxy.clone();
        let agent_bg_worker = AgentBgWorker::spawn(
            hook_events_dir.clone(),
            move |events| {
                let _ = hook_proxy.send_event(AppEvent::HookEvents(events));
            },
            move |updates| {
                let _ = meta_proxy.send_event(AppEvent::AgentMetadataUpdates(updates));
            },
        );
        let snapshot_writer = SnapshotWriter::spawn(config_manager.snapshot_path());
        let current_exe = std::env::current_exe().ok();
        let agy_hook_status = match (agy_hooks_json_path(), current_exe.as_deref()) {
            (Some(p), Some(exe)) => agy_hook_status(&p, exe),
            _ => HookInstallStatus::NotInstalled,
        };
        let codex_hook_status = match (codex_hooks_json_path(), current_exe.as_deref()) {
            (Some(p), Some(exe)) => codex_hook_status(&p, exe),
            _ => HookInstallStatus::NotInstalled,
        };

        Self {
            proxy,
            opts,
            smoke_frames: 0,
            started_at: Instant::now(),
            config_manager,
            config,
            shells,
            pty: Arc::new(LocalConPtyProvider::new()),
            workspaces: Vec::new(),
            pending_restore_tabs: HashMap::new(),
            active_workspace: 0,
            panes: HashMap::new(),
            session_to_pane: HashMap::new(),
            gpu: None,
            ui_state,
            modifiers: ModifiersState::empty(),
            window_focused: true,
            ime: TerminalImeState::default(),
            last_term_viewport_phys: Rect::new(0.0, 0.0, 800.0, 600.0),
            dragging_scrollbar: None,
            hovered_scrollbar_pane: None,
            scroll_accum_y: 0.0,
            last_scroll_activity_at: None,
            selecting_pane: None,
            tui_mouse_pressed_pane: None,
            next_autoscroll_at: None,
            last_click: None,
            cursor_pos_phys: (0.0, 0.0),
            last_cursor_icon: CursorIcon::Default,
            clipboard: Clipboard::new().ok(),
            base_font_size,
            search_matches: Vec::new(),
            search_active_idx: None,
            search_version: 1,
            cursor_blink_visible: true,
            next_cursor_toggle: Instant::now() + CURSOR_BLINK_INTERVAL,
            next_running_pulse: None,
            egui_wants_pointer: false,
            hovered_link: None,
            initialized_viewport_once: false,
            hook_events_dir,
            pty_wakeup_pending: Arc::new(AtomicBool::new(false)),
            resolved_palette,
            theme_version: 1,
            agent_bg_worker,
            last_synced_agents: Vec::new(),
            snapshot_writer,
            snapshot_dirty_since: None,
            agy_hook_status,
            codex_hook_status,
        }
    }

    fn refresh_hook_statuses(&mut self) {
        let current_exe = std::env::current_exe().ok();
        self.agy_hook_status = match (agy_hooks_json_path(), current_exe.as_deref()) {
            (Some(p), Some(exe)) => agy_hook_status(&p, exe),
            _ => HookInstallStatus::NotInstalled,
        };
        self.codex_hook_status = match (codex_hooks_json_path(), current_exe.as_deref()) {
            (Some(p), Some(exe)) => codex_hook_status(&p, exe),
            _ => HookInstallStatus::NotInstalled,
        };
    }

    fn reset_cursor_blink(&mut self) {
        self.cursor_blink_visible = true;
        self.next_cursor_toggle = Instant::now() + CURSOR_BLINK_INTERVAL;
    }

    fn init_workspaces(&mut self) {
        if !self.workspaces.is_empty() {
            return;
        }
        if !self.opts.smoke_test && !self.opts.demo_sample && self.config.general.restore_snapshot {
            if let Some(snap) = load_snapshot(&self.config_manager.snapshot_path()) {
                self.restore_from_snapshot(snap);
                if !self.workspaces.is_empty() {
                    return;
                }
            }
        }
        let (cwd, name) = if self.opts.demo_sample {
            (PathBuf::from(r"C:\Projects\aeterm"), "aeterm".to_string())
        } else {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            let name = cwd
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "Workspace".into());
            (cwd, name)
        };
        let shell = default_shell(&self.shells, self.config.general.default_shell.as_deref());
        let pane_id = self.spawn_pane(shell.clone(), cwd.clone(), &[], 120, 32);
        if self.opts.demo_sample {
            if let Some(rt) = self.panes.get_mut(&pane_id) {
                inject_demo_sample(&rt.terminal);
                rt.activity.lock().set_demo_state(
                    Some("agy"),
                    Some("左侧工具区交互优化"),
                    AgentState::Running,
                );
                rt.last_state = AgentState::Running;
                rt.last_agent_active = true;
            }
            let done_pane = self.spawn_pane(shell.clone(), cwd.clone(), &[], 120, 32);
            if let Some(rt) = self.panes.get_mut(&done_pane) {
                rt.activity.lock().set_demo_state(
                    Some("Codex"),
                    Some("Auth middleware refactor"),
                    AgentState::Completed,
                );
                rt.last_state = AgentState::Completed;
                rt.last_agent_active = true;
                rt.unread_attention = true;
            }
            let idle_pane = self.spawn_pane(shell.clone(), cwd.clone(), &[], 120, 32);
            let mut ws1 = Workspace::new(name, cwd.clone(), Tab::new("左侧工具区交互优化", pane_id));
            ws1.push_tab(Tab::new("Auth middleware refactor", done_pane));
            ws1.push_tab(Tab::new(shell.name.clone(), idle_pane));
            ws1.launch_template = vec![
                LaunchTabSpec {
                    title: Some("agy Agent".into()),
                    shell_id: Some(shell.id.clone()),
                    cwd: None,
                    command: Some("agy".into()),
                },
                LaunchTabSpec {
                    title: Some("Shell".into()),
                    shell_id: None,
                    cwd: None,
                    command: None,
                },
            ];
            ws1.select_tab(0);
            self.workspaces.push(ws1);

            let ws2_dir = PathBuf::from(r"C:\Projects\api-server");
            let ws2_wait_pane = self.spawn_pane(shell.clone(), ws2_dir.clone(), &[], 120, 32);
            if let Some(rt) = self.panes.get_mut(&ws2_wait_pane) {
                rt.activity.lock().set_demo_state(
                    Some("agy"),
                    Some("重构登录鉴权中间件"),
                    AgentState::WaitingApproval,
                );
                rt.last_state = AgentState::WaitingApproval;
                rt.last_agent_active = true;
                rt.unread_attention = true;
            }
            let ws2_cmd_pane = self.spawn_pane(shell.clone(), ws2_dir.clone(), &[], 120, 32);
            if let Some(rt) = self.panes.get_mut(&ws2_cmd_pane) {
                rt.activity
                    .lock()
                    .set_demo_state(None, Some("cargo test"), AgentState::Idle);
            }
            let mut ws2 =
                Workspace::new("api-server", ws2_dir, Tab::new("重构登录鉴权中间件", ws2_wait_pane));
            ws2.push_tab(Tab::new("cargo test", ws2_cmd_pane));
            ws2.select_tab(0);
            self.workspaces.push(ws2);
        } else {
            let tab = Tab::new(shell.name, pane_id);
            self.workspaces.push(Workspace::new(name, cwd, tab));
        }
        self.active_workspace = 0;

        if self.opts.demo_overlay.as_deref() == Some("find") {
            self.refresh_search(self.ui_state.find_query.clone(), false);
        }
    }

    fn ensure_wsl_shell_discovered(&mut self, shell_id: Option<&str>) {
        if let Some(id) = shell_id {
            if id.starts_with("wsl-") && !self.shells.iter().any(|s| s.id == id) {
                for wsl in discover_wsl_shells() {
                    if !self.shells.iter().any(|s| s.id == wsl.id) {
                        self.shells.push(wsl);
                    }
                }
            }
        }
    }

    fn restore_from_snapshot(&mut self, snap: WorkspaceSnapshot) {
        self.pending_restore_tabs.clear();
        if snap.workspaces.is_empty() {
            return;
        }
        let target_active = snap.active_workspace.min(snap.workspaces.len() - 1);
        for (idx, ws_snap) in snap.workspaces.into_iter().enumerate() {
            if idx == target_active && !ws_snap.tabs.is_empty() {
                let mut tabs = Vec::with_capacity(ws_snap.tabs.len());
                let fallback_shell = ws_snap
                    .profile
                    .default_shell
                    .as_deref()
                    .or(self.config.general.default_shell.as_deref())
                    .map(ToString::to_string);
                let extra_env = ws_snap.profile.env.clone();
                let ws_root = ws_snap.root_dir.clone();
                for tab_snap in ws_snap.tabs {
                    let ps = tab_snap.pane;
                    self.ensure_wsl_shell_discovered(Some(ps.shell_id.as_str()));
                    let shell = default_shell(
                        &self.shells,
                        Some(ps.shell_id.as_str()).or(fallback_shell.as_deref()),
                    );
                    let cwd = if ps.cwd.exists() {
                        ps.cwd
                    } else if ws_root.exists() {
                        ws_root.clone()
                    } else {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    };
                    let new_pane_id = self.spawn_pane_with_opts(
                        shell,
                        cwd,
                        &ps.scrollback_tail,
                        100,
                        30,
                        &extra_env,
                        &[],
                    );
                    tabs.push(Tab {
                        id: tab_snap.id,
                        title: tab_snap.title,
                        custom_title: tab_snap.custom_title,
                        pane_id: new_pane_id,
                    });
                }
                let active_tab = ws_snap.active_tab.min(tabs.len() - 1);
                let mut ws = Workspace::from_parts(
                    ws_snap.id,
                    ws_snap.name,
                    ws_snap.root_dir,
                    tabs,
                    active_tab,
                );
                ws.collapsed = ws_snap.collapsed;
                ws.profile = ws_snap.profile;
                ws.launch_template = ws_snap.launch_template;
                self.workspaces.push(ws);
            } else {
                let mut ws = Workspace::from_parts(
                    ws_snap.id,
                    ws_snap.name,
                    ws_snap.root_dir,
                    Vec::new(),
                    0,
                );
                ws.collapsed = ws_snap.collapsed;
                ws.profile = ws_snap.profile;
                ws.launch_template = ws_snap.launch_template;
                if !ws_snap.tabs.is_empty() {
                    self.pending_restore_tabs
                        .insert(ws_snap.id, (ws_snap.tabs, ws_snap.active_tab));
                }
                self.workspaces.push(ws);
            }
        }
        self.active_workspace = target_active;
    }

    fn hydrate_workspace_if_pending(&mut self, ws_idx: usize) -> bool {
        let Some((ws_id, ws_root, ws_default_shell, ws_env)) =
            self.workspaces.get(ws_idx).map(|ws| {
                (
                    ws.id,
                    ws.root_dir.clone(),
                    ws.profile.default_shell.clone(),
                    ws.profile.env.clone(),
                )
            })
        else {
            return false;
        };
        let Some((tab_snaps, saved_active)) = self.pending_restore_tabs.remove(&ws_id) else {
            return false;
        };
        if tab_snaps.is_empty() {
            return false;
        }
        let mut tabs = Vec::with_capacity(tab_snaps.len());
        for tab_snap in tab_snaps {
            let ps = tab_snap.pane;
            self.ensure_wsl_shell_discovered(Some(ps.shell_id.as_str()));
            let shell = default_shell(
                &self.shells,
                Some(ps.shell_id.as_str())
                    .or(ws_default_shell.as_deref())
                    .or(self.config.general.default_shell.as_deref()),
            );
            let cwd = if ps.cwd.exists() {
                ps.cwd
            } else if ws_root.exists() {
                ws_root.clone()
            } else {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
            };
            let new_pane_id = self.spawn_pane_with_opts(
                shell,
                cwd,
                &ps.scrollback_tail,
                100,
                30,
                &ws_env,
                &[],
            );
            tabs.push(Tab {
                id: tab_snap.id,
                title: tab_snap.title,
                custom_title: tab_snap.custom_title,
                pane_id: new_pane_id,
            });
        }
        if let Some(ws) = self.workspaces.get_mut(ws_idx) {
            let active_tab = saved_active.min(tabs.len() - 1);
            let mut mru_tabs = Vec::with_capacity(tabs.len());
            mru_tabs.push(tabs[active_tab].id);
            for t in &tabs {
                if !mru_tabs.contains(&t.id) {
                    mru_tabs.push(t.id);
                }
            }
            ws.tabs = tabs;
            ws.active_tab = active_tab;
            ws.mru_tabs = mru_tabs;
        }
        true
    }

    fn spawn_pane(
        &mut self,
        shell: ShellProfile,
        cwd: PathBuf,
        preview_lines: &[String],
        cols: usize,
        rows: usize,
    ) -> PaneId {
        self.spawn_pane_with_opts(shell, cwd, preview_lines, cols, rows, &[], &[])
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_pane_with_opts(
        &mut self,
        shell: ShellProfile,
        cwd: PathBuf,
        preview_lines: &[String],
        cols: usize,
        rows: usize,
        extra_env: &[(String, String)],
        startup_commands: &[String],
    ) -> PaneId {
        let pane_id = PaneId::new();
        let session_id = SessionId::new();
        let pty_write_provider = Arc::clone(&self.pty);
        let pty_write_fn = Arc::new(move |bytes: Vec<u8>| {
            let _ = pty_write_provider.write(session_id, &bytes);
        });
        let wake_proxy = self.proxy.clone();
        let wake_fn = Arc::new(move || {
            let _ = wake_proxy.send_event(AppEvent::PtyWakeup);
        });
        let clip_fn = Arc::new(|text: String| {
            if let Err(err) = write_clipboard_transient(&text) {
                warn!(%err, "OSC 52 clipboard write failed");
            }
        });

        let terminal = Arc::new(TerminalSession::new(
            session_id,
            cols,
            rows,
            self.config.general.scrollback_lines,
            shell.name.clone(),
            cwd.clone(),
            pty_write_fn,
            wake_fn,
            clip_fn,
        ));
        if !preview_lines.is_empty() {
            terminal.inject_preview_lines(preview_lines);
        }

        let activity = Arc::new(Mutex::new(PaneActivityAnalyzer::new()));
        let output_dirty = Arc::new(AtomicBool::new(false));

        if !self.opts.demo_sample {
            let mut cfg = SessionConfig::new(&shell.program, cols as u16, rows as u16);
            cfg.args = shell.args.clone();
            cfg.cwd = Some(cwd);
            cfg.env = build_session_env(
                extra_env,
                &pane_id.0.to_string(),
                &self.hook_events_dir.to_string_lossy(),
            );

            let ev_proxy = self.proxy.clone();
            let term_for_reader = Arc::clone(&terminal);
            let act_for_reader = Arc::clone(&activity);
            let pane_dirty = Arc::clone(&output_dirty);
            let global_wakeup = Arc::clone(&self.pty_wakeup_pending);
            let cb: SessionEventCallback = Arc::new(move |sid, event| match event {
                SessionEvent::Output(data) => {
                    // Parse VTE and scan bounded activity tail off the UI thread,
                    // then coalesce wakeups into a single lightweight event.
                    term_for_reader.advance(&data);
                    let oscs = term_for_reader.drain_osc_payloads();
                    act_for_reader.lock().on_pty_output(&data, &oscs);
                    pane_dirty.store(true, Ordering::Release);
                    if !global_wakeup.swap(true, Ordering::AcqRel) {
                        let _ = ev_proxy.send_event(AppEvent::PtyBatchReady);
                    }
                }
                SessionEvent::Exited(code) => {
                    let _ = ev_proxy.send_event(AppEvent::PtyExited(sid, code));
                }
                SessionEvent::Error(err) => {
                    warn!(session = %sid, %err, "PTY error");
                }
            });

            match self.pty.spawn(session_id, cfg, cb) {
                Ok(()) => {
                    let cmds: Vec<String> = startup_commands
                        .iter()
                        .map(|c| c.trim())
                        .filter(|c| !c.is_empty())
                        .map(ToString::to_string)
                        .collect();
                    if !cmds.is_empty() {
                        let pty = Arc::clone(&self.pty);
                        std::thread::Builder::new()
                            .name("aeterm-startup-cmd".into())
                            .spawn(move || {
                                std::thread::sleep(Duration::from_millis(160));
                                for (i, cmd) in cmds.iter().enumerate() {
                                    if !pty.is_alive(session_id) {
                                        break;
                                    }
                                    let mut payload = cmd.clone();
                                    payload.push('\r');
                                    let _ = pty.write(session_id, payload.as_bytes());
                                    if i + 1 < cmds.len() {
                                        std::thread::sleep(Duration::from_millis(90));
                                    }
                                }
                            })
                            .ok();
                    }
                }
                Err(err) => {
                    error!(shell = %shell.program, %err, "Failed to spawn shell");
                    terminal.advance(
                        format!("\r\n\x1b[31mFailed to spawn {}: {err}\x1b[0m\r\n", shell.program)
                            .as_bytes(),
                    );
                }
            }
        }

        let initial_title = shell.name.clone();
        self.session_to_pane.insert(session_id, pane_id);
        self.panes.insert(
            pane_id,
            PaneRuntime {
                session_id,
                shell_id: shell.id,
                shell_name: shell.name,
                shell_kind: shell.kind,
                terminal,
                activity,
                output_dirty,
                unread_attention: false,
                last_state: AgentState::Idle,
                last_agent_active: false,
                last_raw_osc_title: initial_title,
                last_cols: cols,
                last_rows: rows,
                last_history_size: 0,
                last_display_offset: 0,
                exited: false,
                cached_snapshot: RenderSnapshot::default(),
                cached_snapshot_gen: 0,
                cached_snapshot_theme_ver: 0,
            },
        );
        pane_id
    }

    fn build_snapshot(&self) -> WorkspaceSnapshot {
        WorkspaceSnapshot {
            version: 2,
            active_workspace: self.active_workspace,
            workspaces: self
                .workspaces
                .iter()
                .map(|ws| {
                    let (active_tab, tabs) = if ws.tabs.is_empty() {
                        if let Some((pending_tabs, pending_active)) =
                            self.pending_restore_tabs.get(&ws.id)
                        {
                            (*pending_active, pending_tabs.clone())
                        } else {
                            (0, Vec::new())
                        }
                    } else {
                        let tabs = ws
                            .tabs
                            .iter()
                            .map(|tab| {
                                let (saved_title, pane) =
                                    if let Some(rt) = self.panes.get(&tab.pane_id) {
                                        let title = if rt.activity.lock().is_agent_active() {
                                            rt.shell_name.clone()
                                        } else {
                                            tab.title.clone()
                                        };
                                        (
                                            title,
                                            PaneSnapshot {
                                                id: tab.pane_id,
                                                shell_id: rt.shell_id.clone(),
                                                cwd: rt.terminal.cwd(),
                                                title: rt.terminal.title(),
                                                scrollback_tail: rt.terminal.scrollback_lines(40),
                                            },
                                        )
                                    } else {
                                        (
                                            tab.title.clone(),
                                            PaneSnapshot {
                                                id: tab.pane_id,
                                                shell_id: "cmd".into(),
                                                cwd: ws.root_dir.clone(),
                                                title: "closed".into(),
                                                scrollback_tail: Vec::new(),
                                            },
                                        )
                                    };
                                TabSnapshot {
                                    id: tab.id,
                                    title: saved_title,
                                    custom_title: tab.custom_title.clone(),
                                    pane,
                                }
                            })
                            .collect();
                        (ws.active_tab, tabs)
                    };
                    SingleWorkspaceSnapshot {
                        id: ws.id,
                        name: ws.name.clone(),
                        root_dir: ws.root_dir.clone(),
                        active_tab,
                        collapsed: ws.collapsed,
                        profile: ws.profile.clone(),
                        launch_template: ws.launch_template.clone(),
                        tabs,
                    }
                })
                .collect(),
        }
    }

    fn save_current_snapshot(&mut self) {
        self.snapshot_dirty_since = Some(Instant::now());
    }

    fn dispatch_snapshot_async(&mut self) {
        self.snapshot_dirty_since = None;
        let snap = self.build_snapshot();
        self.snapshot_writer.write_async(snap);
    }

    fn flush_snapshot_sync(&mut self) {
        self.snapshot_dirty_since = None;
        let snap = self.build_snapshot();
        if let Err(err) = save_snapshot(&self.config_manager.snapshot_path(), &snap) {
            warn!(%err, "Failed to save workspace snapshot");
        }
    }

    fn current_locale(&self) -> UiLocale {
        self.config.general.language.resolve()
    }

    fn set_language(&mut self, lang: LanguageConfig) {
        self.config.general.language = lang;
        if let Err(err) = self.config.save_to_path(&self.config_manager.config_path) {
            warn!(%err, "Failed to persist language preference");
        }
        let tr = i18n::strings(self.current_locale());
        self.ui_state.set_toast(tr.toast_language_updated);
    }

    fn save_config_now(&mut self) {
        let tr = i18n::strings(self.current_locale());
        match self.config.save_to_path(&self.config_manager.config_path) {
            Ok(()) => self.ui_state.set_toast(tr.toast_saved_config),
            Err(err) => {
                warn!(%err, "Failed to save config.toml");
                self.ui_state.set_error_toast(tr.toast_save_failed);
            }
        }
    }

    fn active_pane_id(&self) -> Option<PaneId> {
        self.workspaces
            .get(self.active_workspace)?
            .current_tab()
            .map(|t| t.pane_id)
    }

    fn cancel_terminal_ime(&mut self) {
        if self.ime.is_composing() {
            if let Some(gpu) = &self.gpu {
                self.ime.cancel_composition(&gpu.window);
            } else {
                self.ime.clear();
            }
        }
    }

    fn egui_wants_keyboard_now(&self) -> bool {
        let text_edit_focused = self
            .gpu
            .as_ref()
            .is_some_and(|g| g.egui_ctx.text_edit_focused());
        let any_popup_open = self
            .gpu
            .as_ref()
            .is_some_and(|g| egui::Popup::is_any_open(&g.egui_ctx));
        egui_needs_keyboard_focus(
            self.ui_state.any_modal_open(),
            self.ui_state.tab_switcher.is_some(),
            self.ui_state.context_menu_pos.is_some(),
            self.ui_state.find_focus_pending,
            text_edit_focused,
            any_popup_open,
        )
    }

    fn clear_active_pane_attention(&mut self) {
        if let Some(pid) = self.active_pane_id() {
            if let Some(rt) = self.panes.get_mut(&pid) {
                rt.unread_attention = false;
            }
        }
    }

    fn update_pane_attention(&mut self, pid: PaneId) -> bool {
        let active_pane = self.active_pane_id();
        if let Some(rt) = self.panes.get_mut(&pid) {
            let new_state = rt.activity.lock().state();
            if new_state != rt.last_state {
                let needs_attention = matches!(
                    new_state,
                    AgentState::Completed | AgentState::WaitingApproval | AgentState::Error
                );
                if needs_attention && Some(pid) != active_pane {
                    rt.unread_attention = true;
                }
                rt.last_state = new_state;
                return true;
            }
        }
        false
    }

    fn sync_agent_bg_worker(&mut self) {
        if self.opts.demo_sample {
            return;
        }
        let mut entries = Vec::new();
        for (&pid, rt) in &self.panes {
            let act = rt.activity.lock();
            if !act.is_agent_active() {
                continue;
            }
            let Some(agent_id) = act.agent_id() else {
                continue;
            };
            entries.push(AgentPaneSyncEntry {
                pane_id: pid,
                agent_id: agent_id.to_string(),
                session_id: act.session_id().map(ToOwned::to_owned),
                cwd: rt.terminal.cwd(),
                started_at: act.agent_started_at(),
            });
        }
        entries.sort_by_key(|e| e.pane_id.0);
        if entries != self.last_synced_agents {
            self.last_synced_agents = entries.clone();
            self.agent_bg_worker.sync_panes(entries);
        }
    }

    fn apply_hook_events(&mut self, events: Vec<AgyHookEvent>) -> bool {
        if events.is_empty() || self.opts.demo_sample {
            return false;
        }
        let active_pane = self.active_pane_id();
        let mut changed = false;
        for ev in events {
            let target = self.match_hook_event_pane(&ev, active_pane);
            if let Some(pid) = target {
                if let Some(rt) = self.panes.get_mut(&pid) {
                    rt.activity.lock().on_hook_event(
                        &ev.agent,
                        &ev.hook_event_name,
                        ev.conversation_id.as_deref(),
                        ev.last_user_input.as_deref(),
                        ev.termination_reason.as_deref(),
                        ev.fully_idle,
                    );
                    rt.last_agent_active = true;
                }
                self.update_pane_attention(pid);
                changed = true;
            }
        }
        if changed {
            self.sync_agent_bg_worker();
        }
        changed
    }

    fn apply_metadata_updates(&mut self, updates: Vec<AgentMetadataUpdate>) -> bool {
        if updates.is_empty() || self.opts.demo_sample {
            return false;
        }
        let mut changed = false;
        let mut need_sync = false;
        for upd in updates {
            if let Some(rt) = self.panes.get_mut(&upd.pane_id) {
                let mut act = rt.activity.lock();
                if let Some(sid) = upd.discovered_session_id {
                    if act.session_id() != Some(sid.as_str()) {
                        act.bind_session_id(sid);
                        need_sync = true;
                        changed = true;
                    }
                }
                if let Some(title) = upd.session_title {
                    if act.session_title() != Some(title.as_str()) {
                        act.set_session_title(Some(title));
                        changed = true;
                    }
                }
            }
        }
        if need_sync {
            self.sync_agent_bg_worker();
        }
        changed
    }

    fn match_hook_event_pane(
        &self,
        ev: &aeterm_core::AgyHookEvent,
        active_pane: Option<PaneId>,
    ) -> Option<PaneId> {
        if let Some(ref raw_id) = ev.pane_id {
            if let Ok(uuid) = raw_id.parse() {
                let pid = PaneId(uuid);
                if self.panes.contains_key(&pid) {
                    return Some(pid);
                }
            }
        }

        if let Some(ref cid) = ev.conversation_id {
            if let Some((&pid, _)) = self.panes.iter().find(|(_, rt)| {
                let act = rt.activity.lock();
                act.agent_id() == Some(ev.agent.as_str())
                    && act.session_id() == Some(cid.as_str())
            }) {
                return Some(pid);
            }
        }

        let ev_cwd = ev.cwd.as_deref().map(normalize_dir_key);
        if let Some(ref target_cwd) = ev_cwd {
            if let Some(prompt) = ev.last_user_input.as_deref() {
                if let Some((&pid, _)) = self.panes.iter().find(|(_, rt)| {
                    let act = rt.activity.lock();
                    act.is_agent_active()
                        && act.agent_id() == Some(ev.agent.as_str())
                        && normalize_dir_key(&rt.terminal.cwd().to_string_lossy()) == *target_cwd
                        && act.matches_recent_prompt(prompt)
                }) {
                    return Some(pid);
                }
            }

            if let Some(apid) = active_pane {
                if let Some(rt) = self.panes.get(&apid) {
                    let act = rt.activity.lock();
                    if act.is_agent_active()
                        && act.agent_id() == Some(ev.agent.as_str())
                        && normalize_dir_key(&rt.terminal.cwd().to_string_lossy()) == *target_cwd
                    {
                        return Some(apid);
                    }
                }
            }

            // Only fall back to CWD matching when strictly one active pane of that agent exists there.
            let matching: Vec<PaneId> = self
                .panes
                .iter()
                .filter(|(_, rt)| {
                    let act = rt.activity.lock();
                    act.is_agent_active()
                        && act.agent_id() == Some(ev.agent.as_str())
                        && normalize_dir_key(&rt.terminal.cwd().to_string_lossy()) == *target_cwd
                })
                .map(|(&pid, _)| pid)
                .collect();
            if matching.len() == 1 {
                return Some(matching[0]);
            }
        }

        None
    }

    fn new_tab(&mut self, shell_id: Option<String>) {
        self.new_tab_in_workspace(self.active_workspace, shell_id);
    }

    fn new_tab_in_workspace(&mut self, ws_idx: usize, shell_id: Option<String>) {
        if ws_idx >= self.workspaces.len() {
            return;
        }
        self.cancel_terminal_ime();
        self.hydrate_workspace_if_pending(ws_idx);
        let (cwd, ws_default_shell, ws_env, startup_cmds) = {
            let ws = &self.workspaces[ws_idx];
            let cwd = if ws_idx == self.active_workspace {
                self.active_pane_id()
                    .and_then(|pid| self.panes.get(&pid))
                    .map(|rt| rt.terminal.cwd())
                    .filter(|p| p.exists())
                    .unwrap_or_else(|| ws.root_dir.clone())
            } else {
                ws.root_dir.clone()
            };
            let cwd = if cwd.exists() {
                cwd
            } else {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
            };
            (
                cwd,
                ws.profile.default_shell.clone(),
                ws.profile.env.clone(),
                compose_startup_commands(ws.profile.init_command.as_deref(), None),
            )
        };
        let requested = shell_id.as_deref().or(ws_default_shell.as_deref());
        self.ensure_wsl_shell_discovered(requested);
        let shell = default_shell(
            &self.shells,
            requested.or(self.config.general.default_shell.as_deref()),
        );
        let pane_id = self.spawn_pane_with_opts(
            shell.clone(),
            cwd,
            &[],
            100,
            30,
            &ws_env,
            &startup_cmds,
        );
        let tab = Tab::new(shell.name, pane_id);
        self.active_workspace = ws_idx;
        if let Some(ws) = self.workspaces.get_mut(ws_idx) {
            ws.collapsed = false;
            ws.push_tab(tab);
        }
        self.clear_active_pane_attention();
        self.ui_state.tab_switcher = None;
        self.save_current_snapshot();
    }

    fn launch_workspace_template(&mut self, ws_idx: usize) {
        if ws_idx >= self.workspaces.len() {
            return;
        }
        self.cancel_terminal_ime();
        self.hydrate_workspace_if_pending(ws_idx);
        let (specs, ws_root, ws_profile) = {
            let ws = &self.workspaces[ws_idx];
            (ws.launch_template.clone(), ws.root_dir.clone(), ws.profile.clone())
        };
        if specs.is_empty() {
            self.new_tab_in_workspace(ws_idx, None);
            return;
        }
        let mut first_new_idx: Option<usize> = None;
        let launched_count = specs.len();
        for spec in specs {
            let requested = spec
                .shell_id
                .as_deref()
                .or(ws_profile.default_shell.as_deref());
            self.ensure_wsl_shell_discovered(requested);
            let shell = default_shell(
                &self.shells,
                requested.or(self.config.general.default_shell.as_deref()),
            );
            let resolved_cwd = spec.resolve_cwd(&ws_root);
            let cwd = if resolved_cwd.exists() {
                resolved_cwd
            } else if ws_root.exists() {
                ws_root.clone()
            } else {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
            };
            let startup_cmds = compose_startup_commands(
                ws_profile.init_command.as_deref(),
                spec.command.as_deref(),
            );
            let pane_id = self.spawn_pane_with_opts(
                shell.clone(),
                cwd,
                &[],
                100,
                30,
                &ws_profile.env,
                &startup_cmds,
            );
            let mut tab = Tab::new(shell.name, pane_id);
            if let Some(title) = spec
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                tab.custom_title = Some(title.to_string());
            }
            if let Some(ws) = self.workspaces.get_mut(ws_idx) {
                if first_new_idx.is_none() {
                    first_new_idx = Some(ws.tabs.len());
                }
                ws.push_tab(tab);
            }
        }
        self.active_workspace = ws_idx;
        if let Some(ws) = self.workspaces.get_mut(ws_idx) {
            ws.collapsed = false;
            if let Some(idx) = first_new_idx {
                ws.select_tab(idx);
            }
        }
        self.clear_active_pane_attention();
        self.ui_state.tab_switcher = None;
        self.ui_state.set_toast(i18n::template_launched_toast(
            self.current_locale(),
            launched_count,
        ));
        self.save_current_snapshot();
    }

    fn capture_workspace_template(&self, ws_idx: usize) -> Vec<LaunchTabSpec> {
        let Some(ws) = self.workspaces.get(ws_idx) else {
            return Vec::new();
        };
        if !ws.tabs.is_empty() {
            ws.tabs
                .iter()
                .map(|tab| {
                    let rt = self.panes.get(&tab.pane_id);
                    let shell_id = rt.and_then(|r| {
                        if ws.profile.default_shell.as_deref() == Some(r.shell_id.as_str()) {
                            None
                        } else {
                            Some(r.shell_id.clone())
                        }
                    });
                    let cwd = rt.and_then(|r| relative_or_abs_cwd(&r.terminal.cwd(), &ws.root_dir));
                    let command = rt.and_then(|r| {
                        let act = r.activity.lock();
                        match act.agent_id() {
                            Some("agy") => Some("agy".to_string()),
                            Some("codex") => Some("codex".to_string()),
                            _ => None,
                        }
                    });
                    LaunchTabSpec {
                        title: tab.custom_title.clone(),
                        shell_id,
                        cwd,
                        command,
                    }
                })
                .collect()
        } else if let Some((pending, _)) = self.pending_restore_tabs.get(&ws.id) {
            pending
                .iter()
                .map(|tab_snap| {
                    let shell_id = if ws.profile.default_shell.as_deref()
                        == Some(tab_snap.pane.shell_id.as_str())
                    {
                        None
                    } else {
                        Some(tab_snap.pane.shell_id.clone())
                    };
                    LaunchTabSpec {
                        title: tab_snap.custom_title.clone(),
                        shell_id,
                        cwd: relative_or_abs_cwd(&tab_snap.pane.cwd, &ws.root_dir),
                        command: None,
                    }
                })
                .collect()
        } else {
            Vec::new()
        }
    }

    fn save_workspace_template_from_current(&mut self, ws_idx: usize) {
        let specs = self.capture_workspace_template(ws_idx);
        if specs.is_empty() {
            return;
        }
        let count = specs.len();
        if let Some(ws) = self.workspaces.get_mut(ws_idx) {
            ws.launch_template = specs;
        }
        self.ui_state
            .set_toast(i18n::template_saved_toast(self.current_locale(), count));
        self.save_current_snapshot();
    }

    fn close_all_tabs_in_workspace(&mut self, ws_idx: usize) {
        let Some(ws_id) = self.workspaces.get(ws_idx).map(|ws| ws.id) else {
            return;
        };
        self.pending_restore_tabs.remove(&ws_id);
        let removed_tabs = if let Some(ws) = self.workspaces.get_mut(ws_idx) {
            ws.clear_tabs()
        } else {
            return;
        };
        for tab in removed_tabs {
            self.clear_transient_pane_state(tab.pane_id);
            self.kill_and_remove_pane(tab.pane_id);
        }
        if ws_idx == self.active_workspace {
            self.cancel_terminal_ime();
            self.ui_state.tab_switcher = None;
            self.ui_state.renaming_tab = None;
            self.ui_state.dragging_tab = None;
            self.ui_state.dragging_sidebar_tab = None;
            self.search_matches.clear();
            self.search_active_idx = None;
            self.search_version = self.search_version.wrapping_add(1);
        }
        let tr = i18n::strings(self.current_locale());
        self.ui_state.set_toast(tr.toast_ws_dormant);
        self.save_current_snapshot();
    }

    fn move_workspace(&mut self, from: usize, to: usize) {
        if let Some(new_active) =
            move_workspace_vec(&mut self.workspaces, self.active_workspace, from, to)
        {
            self.active_workspace = new_active;
            self.save_current_snapshot();
        }
    }

    fn open_edit_workspace_modal(&mut self, ws_idx: usize) {
        let Some(ws) = self.workspaces.get(ws_idx) else {
            return;
        };
        let template_rows = ws
            .launch_template
            .iter()
            .map(LaunchTabDraft::from_spec)
            .collect();
        self.ui_state.editing_workspace = Some(crate::ui::EditWorkspaceState {
            ws_idx,
            name: ws.name.clone(),
            root_dir: ws.root_dir.to_string_lossy().to_string(),
            default_shell: ws.profile.default_shell.clone(),
            env_rows: ws.profile.env.clone(),
            init_command: ws.profile.init_command.clone().unwrap_or_default(),
            template_rows,
            error: None,
            focus_pending: true,
        });
    }

    fn duplicate_tab_in_workspace(&mut self, ws_idx: usize, idx: usize) {
        let (shell_id, cwd, ws_env, startup_cmds) = {
            let Some(ws) = self.workspaces.get(ws_idx) else {
                return;
            };
            let Some(tab) = ws.tabs.get(idx) else {
                return;
            };
            let rt = self.panes.get(&tab.pane_id);
            let shell_id = rt
                .map(|r| r.shell_id.clone())
                .or_else(|| ws.profile.default_shell.clone());
            let cwd = rt
                .map(|r| r.terminal.cwd())
                .filter(|p| p.exists())
                .unwrap_or_else(|| ws.root_dir.clone());
            (
                shell_id,
                cwd,
                ws.profile.env.clone(),
                compose_startup_commands(ws.profile.init_command.as_deref(), None),
            )
        };
        self.ensure_wsl_shell_discovered(shell_id.as_deref());
        let shell = default_shell(
            &self.shells,
            shell_id
                .as_deref()
                .or(self.config.general.default_shell.as_deref()),
        );
        let pane_id = self.spawn_pane_with_opts(
            shell.clone(),
            cwd,
            &[],
            100,
            30,
            &ws_env,
            &startup_cmds,
        );
        let tab = Tab::new(shell.name, pane_id);
        self.active_workspace = ws_idx;
        if let Some(ws) = self.workspaces.get_mut(ws_idx) {
            ws.collapsed = false;
            ws.insert_tab(idx + 1, tab);
        }
        self.clear_active_pane_attention();
        self.ui_state.tab_switcher = None;
        self.save_current_snapshot();
    }

    fn select_tab(&mut self, idx: usize) {
        self.select_workspace_tab(self.active_workspace, idx);
    }

    fn select_workspace_tab(&mut self, ws_idx: usize, tab_idx: usize) {
        if ws_idx >= self.workspaces.len() {
            return;
        }
        let hydrated = self.hydrate_workspace_if_pending(ws_idx);
        let ws_changed = ws_idx != self.active_workspace;
        let tab_changed = self
            .workspaces
            .get_mut(ws_idx)
            .is_some_and(|ws| {
                let changed = ws.select_tab(tab_idx);
                if changed {
                    ws.collapsed = false;
                }
                changed
            });
        if hydrated || ws_changed || tab_changed {
            self.cancel_terminal_ime();
            self.scroll_accum_y = 0.0;
            self.active_workspace = ws_idx;
            self.clear_active_pane_attention();
            if ws_changed {
                self.ui_state.tab_switcher = None;
                self.ui_state.renaming_tab = None;
                self.ui_state.dragging_tab = None;
                self.ui_state.dragging_sidebar_tab = None;
            }
            if self.ui_state.show_find {
                self.refresh_search(
                    self.ui_state.find_query.clone(),
                    self.ui_state.find_case_sensitive,
                );
            }
            self.save_current_snapshot();
        }
    }

    fn close_tab(&mut self, idx: usize) {
        self.close_tab_in_workspace(self.active_workspace, idx);
    }

    fn close_tab_in_workspace(&mut self, ws_idx: usize, tab_idx: usize) {
        let (removed_pane, became_empty) = {
            let Some(ws) = self.workspaces.get_mut(ws_idx) else {
                return;
            };
            let Some(tab) = ws.remove_tab(tab_idx) else {
                return;
            };
            (tab.pane_id, ws.tabs.is_empty())
        };

        self.clear_transient_pane_state(removed_pane);
        self.kill_and_remove_pane(removed_pane);

        self.ui_state.renaming_tab = None;
        self.ui_state.dragging_sidebar_tab = None;
        if ws_idx == self.active_workspace {
            self.cancel_terminal_ime();
            self.ui_state.tab_switcher = None;
            self.ui_state.dragging_tab = None;
            if became_empty {
                self.search_matches.clear();
                self.search_active_idx = None;
                self.search_version = self.search_version.wrapping_add(1);
            }
        }

        // Keep the workspace alive in Dormant state when its last tab closes.
        self.save_current_snapshot();
    }

    fn close_other_tabs_in_workspace(&mut self, ws_idx: usize, keep_idx: usize) {
        let removed_panes: Vec<PaneId> = {
            let Some(ws) = self.workspaces.get_mut(ws_idx) else {
                return;
            };
            if keep_idx >= ws.tabs.len() {
                return;
            }
            let kept = ws.tabs.remove(keep_idx);
            let keep_id = kept.id;
            let removed = ws.tabs.drain(..).map(|t| t.pane_id).collect();
            ws.tabs.push(kept);
            ws.active_tab = 0;
            ws.mru_tabs = vec![keep_id];
            removed
        };

        for pid in removed_panes {
            self.clear_transient_pane_state(pid);
            self.kill_and_remove_pane(pid);
        }
        self.ui_state.tab_switcher = None;
        self.ui_state.renaming_tab = None;
        self.ui_state.dragging_tab = None;
        self.ui_state.dragging_sidebar_tab = None;
        self.save_current_snapshot();
    }

    fn close_tabs_to_right_in_workspace(&mut self, ws_idx: usize, idx: usize) {
        let removed_panes: Vec<PaneId> = {
            let Some(ws) = self.workspaces.get_mut(ws_idx) else {
                return;
            };
            if idx + 1 >= ws.tabs.len() {
                return;
            }
            let active_id = ws.current_tab().map(|t| t.id);
            let removed: Vec<PaneId> = ws.tabs.drain((idx + 1)..).map(|t| t.pane_id).collect();
            ws.mru_tabs.retain(|&tid| ws.tabs.iter().any(|t| t.id == tid));
            if let Some(aid) = active_id {
                if let Some(new_idx) = ws.tab_index_by_id(aid) {
                    ws.active_tab = new_idx;
                } else {
                    let next_idx = ws
                        .mru_tabs
                        .iter()
                        .find_map(|&tid| ws.tab_index_by_id(tid))
                        .unwrap_or(idx);
                    ws.active_tab = next_idx;
                    let next_id = ws.tabs[next_idx].id;
                    ws.touch_mru(next_id);
                }
            }
            removed
        };

        for pid in removed_panes {
            self.clear_transient_pane_state(pid);
            self.kill_and_remove_pane(pid);
        }
        self.ui_state.tab_switcher = None;
        self.ui_state.renaming_tab = None;
        self.ui_state.dragging_tab = None;
        self.ui_state.dragging_sidebar_tab = None;
        self.save_current_snapshot();
    }

    fn move_tab_in_workspace(&mut self, ws_idx: usize, from: usize, to: usize) {
        let moved = self
            .workspaces
            .get_mut(ws_idx)
            .is_some_and(|ws| ws.move_tab(from, to));
        if moved {
            self.save_current_snapshot();
        }
    }

    fn clear_transient_pane_state(&mut self, pane_id: PaneId) {
        if self.selecting_pane == Some(pane_id) {
            self.selecting_pane = None;
            self.next_autoscroll_at = None;
        }
        if self.hovered_scrollbar_pane == Some(pane_id) {
            self.hovered_scrollbar_pane = None;
        }
        if self.dragging_scrollbar.is_some_and(|d| d.pane_id == pane_id) {
            self.dragging_scrollbar = None;
        }
        if self.tui_mouse_pressed_pane.is_some_and(|(p, _)| p == pane_id) {
            self.tui_mouse_pressed_pane = None;
        }
    }

    fn step_tab_switcher(&mut self, forward: bool) {
        let Some(ws) = self.workspaces.get(self.active_workspace) else {
            return;
        };
        if ws.tabs.len() <= 1 {
            return;
        }
        if let Some(ref mut sw) = self.ui_state.tab_switcher {
            let len = sw.order.len();
            if len == 0 {
                self.ui_state.tab_switcher = None;
                return;
            }
            sw.selected = if forward {
                (sw.selected + 1) % len
            } else {
                (sw.selected + len - 1) % len
            };
        } else {
            let order = ws.mru_order();
            let len = order.len();
            if len <= 1 {
                return;
            }
            let selected = if forward { 1 % len } else { len - 1 };
            self.ui_state.tab_switcher = Some(TabSwitcherState { order, selected });
        }
    }

    fn commit_tab_switcher(&mut self, explicit_id: Option<TabId>) {
        let Some(sw) = self.ui_state.tab_switcher.take() else {
            return;
        };
        let target_id = explicit_id.or_else(|| sw.order.get(sw.selected).copied());
        if let Some(tid) = target_id {
            let changed = self
                .workspaces
                .get_mut(self.active_workspace)
                .is_some_and(|ws| ws.select_tab_by_id(tid));
            if changed {
                self.cancel_terminal_ime();
                self.clear_active_pane_attention();
                if self.ui_state.show_find {
                    self.refresh_search(
                        self.ui_state.find_query.clone(),
                        self.ui_state.find_case_sensitive,
                    );
                }
                self.save_current_snapshot();
            }
        }
    }

    fn find_tab_location_by_pane(&self, pane_id: PaneId) -> Option<(usize, usize)> {
        for (ws_idx, ws) in self.workspaces.iter().enumerate() {
            if let Some(tab_idx) = ws.tabs.iter().position(|t| t.pane_id == pane_id) {
                return Some((ws_idx, tab_idx));
            }
        }
        None
    }

    fn kill_and_remove_pane(&mut self, pane_id: PaneId) {
        if let Some(rt) = self.panes.remove(&pane_id) {
            self.session_to_pane.remove(&rt.session_id);
            let _ = self.pty.kill(rt.session_id);
            self.sync_agent_bg_worker();
        }
    }

    fn refresh_search(&mut self, query: String, case_sensitive: bool) {
        self.ui_state.find_query = query.clone();
        self.ui_state.find_case_sensitive = case_sensitive;
        if let Some(pid) = self.active_pane_id() {
            if let Some(rt) = self.panes.get(&pid) {
                self.search_matches = rt.terminal.search(&query, case_sensitive);
                self.search_active_idx = if self.search_matches.is_empty() {
                    None
                } else {
                    Some(self.search_matches.len() - 1)
                };
                if let Some(i) = self.search_active_idx {
                    rt.terminal.scroll_to_line(self.search_matches[i].line);
                }
            }
        } else {
            self.search_matches.clear();
            self.search_active_idx = None;
        }
        self.search_version = self.search_version.wrapping_add(1);
        self.ui_state.find_match_count = self.search_matches.len();
        self.ui_state.find_active_idx = self.search_active_idx;
    }

    fn step_search(&mut self, forward: bool) {
        if self.search_matches.is_empty() {
            return;
        }
        let len = self.search_matches.len();
        let next = match self.search_active_idx {
            Some(i) if forward => (i + 1) % len,
            Some(i) => (i + len - 1) % len,
            None => 0,
        };
        self.search_active_idx = Some(next);
        self.search_version = self.search_version.wrapping_add(1);
        self.ui_state.find_active_idx = Some(next);
        if let Some(pid) = self.active_pane_id() {
            if let Some(rt) = self.panes.get(&pid) {
                rt.terminal.scroll_to_line(self.search_matches[next].line);
            }
        }
    }

    fn apply_theme_by_name(&mut self, name: &str) {
        if let Some(preset) = ThemeConfig::by_name(name) {
            self.resolved_palette = preset.resolved_palette();
            self.theme_version = self.theme_version.wrapping_add(1);
            self.config.appearance.theme = preset.clone();
            if let Some(gpu) = &self.gpu {
                apply_egui_theme(&gpu.egui_ctx, &preset);
            }
            let msg = i18n::theme_toast(self.current_locale(), &preset.name);
            self.ui_state.set_toast(msg);
        }
    }

    fn adjust_zoom(&mut self, new_size: f32) {
        let clamped = new_size.clamp(9.0, 32.0).round();
        self.config.font.size = clamped;
        self.ui_state.show_zoom_hud(clamped, self.base_font_size);
    }

    fn open_new_workspace_modal(&mut self) {
        let cwd = self
            .active_pane_id()
            .and_then(|pid| self.panes.get(&pid))
            .map(|rt| sanitize_dir_path(&rt.terminal.cwd().to_string_lossy()))
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| {
                self.workspaces
                    .get(self.active_workspace)
                    .map(|w| w.root_dir.clone())
            })
            .unwrap_or_else(|| PathBuf::from("."));
        self.ui_state.show_new_workspace = true;
        self.ui_state.new_ws_focus_pending = true;
        self.ui_state.new_ws_name.clear();
        self.ui_state.new_ws_name_edited = false;
        self.ui_state.new_ws_error = None;
        self.ui_state.new_ws_dir = cwd.to_string_lossy().to_string();
    }

    fn execute_palette_cmd(&mut self, cmd: PaletteCmd) {
        match cmd {
            PaletteCmd::NewWorkspace => self.open_new_workspace_modal(),
            PaletteCmd::EditCurrentWorkspace => {
                self.open_edit_workspace_modal(self.active_workspace);
            }
            PaletteCmd::LaunchWorkspaceTemplate => {
                self.launch_workspace_template(self.active_workspace);
            }
            PaletteCmd::SaveWorkspaceTemplate => {
                self.save_workspace_template_from_current(self.active_workspace);
            }
            PaletteCmd::CloseAllTabsInWorkspace => {
                self.close_all_tabs_in_workspace(self.active_workspace);
            }
            PaletteCmd::NewTab => self.new_tab(None),
            PaletteCmd::DuplicateTab => {
                if let Some(idx) = self
                    .workspaces
                    .get(self.active_workspace)
                    .map(|w| w.active_tab)
                {
                    self.duplicate_tab_in_workspace(self.active_workspace, idx);
                }
            }
            PaletteCmd::CloseTab => {
                if let Some(idx) = self
                    .workspaces
                    .get(self.active_workspace)
                    .map(|w| w.active_tab)
                {
                    self.close_tab(idx);
                }
            }
            PaletteCmd::Find => {
                self.ui_state.show_find = true;
                self.ui_state.find_focus_pending = true;
            }
            PaletteCmd::ToggleSidebar => {
                self.config.general.show_sidebar = !self.config.general.show_sidebar;
            }
            PaletteCmd::OpenSettings => {
                self.ui_state.show_settings = !self.ui_state.show_settings;
                if self.ui_state.show_settings {
                    self.refresh_hook_statuses();
                }
            }
            PaletteCmd::CycleBackdrop => {
                self.config.appearance.backdrop = self.config.appearance.backdrop.next();
                if let Some(gpu) = &self.gpu {
                    apply_win11_backdrop(&gpu.window, self.config.appearance.backdrop);
                }
                let tr = i18n::strings(self.current_locale());
                let label = if matches!(
                    self.config.appearance.backdrop,
                    aeterm_core::BackdropMode::None
                ) {
                    tr.backdrop_solid
                } else {
                    self.config.appearance.backdrop.label()
                };
                self.ui_state
                    .set_toast(i18n::backdrop_toast(self.current_locale(), label));
            }
            PaletteCmd::ClearTerminal => {
                if let Some(pid) = self.active_pane_id() {
                    if let Some(rt) = self.panes.get(&pid) {
                        rt.terminal.clear_screen();
                    }
                }
            }
            PaletteCmd::CopySelection => self.copy_selection(true),
            PaletteCmd::PasteClipboard => self.paste_clipboard(),
            PaletteCmd::JumpToBottom => {
                if let Some(pid) = self.active_pane_id() {
                    if let Some(rt) = self.panes.get(&pid) {
                        rt.terminal.scroll_to_bottom();
                    }
                }
            }
            PaletteCmd::ZoomIn => self.adjust_zoom(self.config.font.size + 1.0),
            PaletteCmd::ZoomOut => self.adjust_zoom(self.config.font.size - 1.0),
            PaletteCmd::ZoomReset => self.adjust_zoom(self.base_font_size),
            PaletteCmd::ApplyThemeObsidian => self.apply_theme_by_name("Obsidian"),
            PaletteCmd::ApplyThemeCharcoal => self.apply_theme_by_name("Windows Charcoal"),
            PaletteCmd::ApplyThemeCampbell => self.apply_theme_by_name("Campbell"),
            PaletteCmd::ApplyThemeOneHalf => self.apply_theme_by_name("One Half Dark"),
            PaletteCmd::ApplyThemeLight => self.apply_theme_by_name("Windows Light"),
            PaletteCmd::SetLanguageAuto => self.set_language(LanguageConfig::Auto),
            PaletteCmd::SetLanguageZhCn => self.set_language(LanguageConfig::ZhCn),
            PaletteCmd::SetLanguageEnUs => self.set_language(LanguageConfig::EnUs),
        }
    }

    fn handle_ui_actions(&mut self, actions: Vec<UiAction>, event_loop: &ActiveEventLoop) {
        if actions.is_empty() {
            return;
        }
        for action in actions {
            match action {
                UiAction::ToggleSidebar => {
                    self.config.general.show_sidebar = !self.config.general.show_sidebar;
                }
                UiAction::ResizeSidebar(w) => {
                    self.config.general.sidebar_width = w.clamp(180.0, 360.0);
                }
                UiAction::SaveSidebarWidth => {
                    if let Err(err) = self.config.save_to_path(&self.config_manager.config_path) {
                        warn!(%err, "Failed to save sidebar width");
                    }
                }
                UiAction::SelectWorkspace(idx) => {
                    if idx < self.workspaces.len() {
                        let hydrated = self.hydrate_workspace_if_pending(idx);
                        let changed = idx != self.active_workspace;
                        let was_collapsed = self.workspaces[idx].collapsed;
                        if changed {
                            self.cancel_terminal_ime();
                            self.active_workspace = idx;
                            self.ui_state.tab_switcher = None;
                            self.ui_state.renaming_tab = None;
                            self.ui_state.dragging_tab = None;
                            self.ui_state.dragging_sidebar_tab = None;
                        }
                        if was_collapsed {
                            self.workspaces[idx].collapsed = false;
                        }
                        if hydrated || changed || was_collapsed {
                            self.clear_active_pane_attention();
                            self.save_current_snapshot();
                        }
                    }
                }
                UiAction::LaunchWorkspaceTemplate(ws_idx) => {
                    self.launch_workspace_template(ws_idx);
                }
                UiAction::SaveWorkspaceTemplateFromCurrent(ws_idx) => {
                    self.save_workspace_template_from_current(ws_idx);
                }
                UiAction::CloseAllTabsInWorkspace(ws_idx) => {
                    self.close_all_tabs_in_workspace(ws_idx);
                }
                UiAction::MoveWorkspace { from, to } => {
                    self.move_workspace(from, to);
                }
                UiAction::OpenEditWorkspace(ws_idx) => {
                    self.open_edit_workspace_modal(ws_idx);
                }
                UiAction::CaptureTemplateIntoEditor(ws_idx) => {
                    let specs = self.capture_workspace_template(ws_idx);
                    if let Some(ref mut ed) = self.ui_state.editing_workspace {
                        if ed.ws_idx == ws_idx {
                            ed.template_rows = specs
                                .iter()
                                .map(LaunchTabDraft::from_spec)
                                .collect();
                        }
                    }
                }
                UiAction::BrowseEditWorkspaceDir => {
                    let start = self
                        .ui_state
                        .editing_workspace
                        .as_ref()
                        .map(|ed| sanitize_dir_path(&ed.root_dir))
                        .unwrap_or_else(|| PathBuf::from("."));
                    let title = i18n::strings(self.current_locale()).folder_picker_title;
                    let proxy = self.proxy.clone();
                    std::thread::Builder::new()
                        .name("aeterm-folder-picker".into())
                        .spawn(move || {
                            let mut dlg = rfd::FileDialog::new().set_title(title);
                            if start.is_dir() {
                                dlg = dlg.set_directory(&start);
                            }
                            let picked = dlg.pick_folder();
                            let _ = proxy.send_event(AppEvent::FolderPicked(picked));
                        })
                        .ok();
                }
                UiAction::UpdateWorkspaceSettings {
                    idx,
                    name,
                    root_dir,
                    create_dir_if_missing,
                    profile,
                    launch_template,
                } => {
                    let tr = i18n::strings(self.current_locale());
                    let cleaned = sanitize_dir_path(&root_dir.to_string_lossy());
                    if cleaned.as_os_str().is_empty() {
                        if let Some(ref mut ed) = self.ui_state.editing_workspace {
                            ed.error = Some(tr.new_ws_dir_empty_err.into());
                        }
                        continue;
                    }
                    if !cleaned.exists() {
                        if create_dir_if_missing {
                            if let Err(err) = std::fs::create_dir_all(&cleaned) {
                                if let Some(ref mut ed) = self.ui_state.editing_workspace {
                                    ed.error = Some(format!(
                                        "{}: {err}",
                                        tr.new_ws_create_dir_err_prefix
                                    ));
                                }
                                continue;
                            }
                        } else {
                            if let Some(ref mut ed) = self.ui_state.editing_workspace {
                                ed.error = Some(tr.new_ws_dir_missing.into());
                            }
                            continue;
                        }
                    }
                    if !cleaned.is_dir() {
                        if let Some(ref mut ed) = self.ui_state.editing_workspace {
                            ed.error = Some(tr.new_ws_dir_is_file.into());
                        }
                        continue;
                    }
                    let final_name = {
                        let trimmed = name.trim();
                        if trimmed.is_empty() {
                            infer_workspace_name(&cleaned)
                        } else {
                            trimmed.to_string()
                        }
                    };
                    if let Some(ws) = self.workspaces.get_mut(idx) {
                        ws.name = final_name.clone();
                        ws.root_dir = cleaned;
                        ws.profile = profile.normalized();
                        ws.launch_template = launch_template
                            .into_iter()
                            .map(|s| s.normalized())
                            .collect();
                    }
                    self.ui_state.editing_workspace = None;
                    self.ui_state
                        .set_toast(i18n::workspace_updated_toast(self.current_locale(), &final_name));
                    self.save_current_snapshot();
                }
                UiAction::ToggleWorkspaceCollapsed(idx) => {
                    if let Some(ws) = self.workspaces.get_mut(idx) {
                        ws.collapsed = !ws.collapsed;
                        self.save_current_snapshot();
                    }
                }
                UiAction::SelectWorkspaceTab { ws_idx, tab_idx } => {
                    self.select_workspace_tab(ws_idx, tab_idx);
                }
                UiAction::NewTabInWorkspace { ws_idx, shell_id } => {
                    self.new_tab_in_workspace(ws_idx, shell_id);
                }
                UiAction::CloseTabInWorkspace { ws_idx, tab_idx } => {
                    self.close_tab_in_workspace(ws_idx, tab_idx);
                }
                UiAction::DuplicateTabInWorkspace { ws_idx, tab_idx } => {
                    self.duplicate_tab_in_workspace(ws_idx, tab_idx);
                }
                UiAction::CloseOtherTabsInWorkspace { ws_idx, keep_idx } => {
                    self.close_other_tabs_in_workspace(ws_idx, keep_idx);
                }
                UiAction::CloseTabsToRightInWorkspace { ws_idx, idx } => {
                    self.close_tabs_to_right_in_workspace(ws_idx, idx);
                }
                UiAction::MoveTabInWorkspace { ws_idx, from, to } => {
                    self.move_tab_in_workspace(ws_idx, from, to);
                }
                UiAction::RenameTabInWorkspace {
                    ws_idx,
                    tab_idx,
                    title,
                } => {
                    if let Some(ws) = self.workspaces.get_mut(ws_idx) {
                        if let Some(tab) = ws.tabs.get_mut(tab_idx) {
                            let is_agent = self
                                .panes
                                .get(&tab.pane_id)
                                .is_some_and(|rt| rt.activity.lock().is_agent_active());
                            if !is_agent {
                                tab.custom_title = title;
                                self.save_current_snapshot();
                            }
                        }
                    }
                }
                UiAction::InstallAgyHook => {
                    let tr = i18n::strings(self.current_locale());
                    let res = (|| -> anyhow::Result<()> {
                        let hooks_path = agy_hooks_json_path()
                            .ok_or_else(|| anyhow::anyhow!("cannot locate home directory"))?;
                        let exe = std::env::current_exe()?;
                        install_agy_hook(&hooks_path, &exe)
                    })();
                    match res {
                        Ok(()) => {
                            self.refresh_hook_statuses();
                            self.ui_state.set_toast(tr.toast_agy_hook_installed);
                        }
                        Err(err) => {
                            warn!(%err, "Failed to install agy hook");
                            self.ui_state
                                .set_error_toast(format!("{}: {err}", tr.toast_agy_hook_failed));
                        }
                    }
                }
                UiAction::UninstallAgyHook => {
                    let tr = i18n::strings(self.current_locale());
                    let res = (|| -> anyhow::Result<()> {
                        let hooks_path = agy_hooks_json_path()
                            .ok_or_else(|| anyhow::anyhow!("cannot locate home directory"))?;
                        uninstall_agy_hook(&hooks_path)
                    })();
                    match res {
                        Ok(()) => {
                            self.refresh_hook_statuses();
                            self.ui_state.set_toast(tr.toast_agy_hook_uninstalled);
                        }
                        Err(err) => {
                            warn!(%err, "Failed to uninstall agy hook");
                            self.ui_state
                                .set_error_toast(format!("{}: {err}", tr.toast_agy_hook_failed));
                        }
                    }
                }
                UiAction::InstallCodexHook => {
                    let tr = i18n::strings(self.current_locale());
                    let res = (|| -> anyhow::Result<()> {
                        let hooks_path = codex_hooks_json_path()
                            .ok_or_else(|| anyhow::anyhow!("cannot locate home directory"))?;
                        let exe = std::env::current_exe()?;
                        install_codex_hook(&hooks_path, &exe)
                    })();
                    match res {
                        Ok(()) => {
                            self.refresh_hook_statuses();
                            self.ui_state.set_toast(tr.toast_codex_hook_installed);
                        }
                        Err(err) => {
                            warn!(%err, "Failed to install Codex hook");
                            self.ui_state
                                .set_error_toast(format!("{}: {err}", tr.toast_codex_hook_failed));
                        }
                    }
                }
                UiAction::UninstallCodexHook => {
                    let tr = i18n::strings(self.current_locale());
                    let res = (|| -> anyhow::Result<()> {
                        let hooks_path = codex_hooks_json_path()
                            .ok_or_else(|| anyhow::anyhow!("cannot locate home directory"))?;
                        uninstall_codex_hook(&hooks_path)
                    })();
                    match res {
                        Ok(()) => {
                            self.refresh_hook_statuses();
                            self.ui_state.set_toast(tr.toast_codex_hook_uninstalled);
                        }
                        Err(err) => {
                            warn!(%err, "Failed to uninstall Codex hook");
                            self.ui_state
                                .set_error_toast(format!("{}: {err}", tr.toast_codex_hook_failed));
                        }
                    }
                }
                UiAction::BrowseWorkspaceDir => {
                    let start = sanitize_dir_path(&self.ui_state.new_ws_dir);
                    let title = i18n::strings(self.current_locale()).folder_picker_title;
                    let proxy = self.proxy.clone();
                    std::thread::Builder::new()
                        .name("aeterm-folder-picker".into())
                        .spawn(move || {
                            let mut dlg = rfd::FileDialog::new().set_title(title);
                            if start.is_dir() {
                                dlg = dlg.set_directory(&start);
                            }
                            let picked = dlg.pick_folder();
                            let _ = proxy.send_event(AppEvent::FolderPicked(picked));
                        })
                        .ok();
                }
                UiAction::CreateWorkspace {
                    name,
                    root_dir,
                    create_dir_if_missing,
                    start_dormant,
                } => {
                    let tr = i18n::strings(self.current_locale());
                    let cleaned = sanitize_dir_path(&root_dir.to_string_lossy());
                    if cleaned.as_os_str().is_empty() {
                        self.ui_state.new_ws_error = Some(tr.new_ws_dir_empty_err.into());
                        continue;
                    }
                    if !cleaned.exists() {
                        if create_dir_if_missing {
                            if let Err(err) = std::fs::create_dir_all(&cleaned) {
                                self.ui_state.new_ws_error = Some(format!(
                                    "{}: {err}",
                                    tr.new_ws_create_dir_err_prefix
                                ));
                                continue;
                            }
                        } else {
                            self.ui_state.new_ws_error = Some(tr.new_ws_dir_missing.into());
                            continue;
                        }
                    }
                    if !cleaned.is_dir() {
                        self.ui_state.new_ws_error = Some(tr.new_ws_dir_is_file.into());
                        continue;
                    }

                    let final_name = {
                        let trimmed = name.trim();
                        if trimmed.is_empty() {
                            infer_workspace_name(&cleaned)
                        } else {
                            trimmed.to_string()
                        }
                    };
                    if start_dormant {
                        self.workspaces
                            .push(Workspace::new_dormant(final_name.clone(), cleaned));
                    } else {
                        let shell =
                            default_shell(&self.shells, self.config.general.default_shell.as_deref());
                        let pane = self.spawn_pane(shell.clone(), cleaned.clone(), &[], 100, 30);
                        let tab = Tab::new(shell.name, pane);
                        self.workspaces
                            .push(Workspace::new(final_name.clone(), cleaned, tab));
                    }
                    self.active_workspace = self.workspaces.len() - 1;
                    self.ui_state.show_new_workspace = false;
                    self.ui_state.new_ws_name.clear();
                    self.ui_state.new_ws_name_edited = false;
                    self.ui_state.new_ws_dir.clear();
                    self.ui_state.new_ws_start_dormant = false;
                    self.ui_state.new_ws_error = None;
                    self.ui_state
                        .set_toast(i18n::workspace_created_toast(self.current_locale(), &final_name));
                    self.save_current_snapshot();
                }
                UiAction::RenameWorkspace { idx, name } => {
                    if let Some(ws) = self.workspaces.get_mut(idx) {
                        ws.name = name;
                        self.save_current_snapshot();
                    }
                }
                UiAction::DeleteWorkspace(idx) => {
                    if self.workspaces.len() > 1 && idx < self.workspaces.len() {
                        let ws = self.workspaces.remove(idx);
                        self.pending_restore_tabs.remove(&ws.id);
                        for tab in ws.tabs {
                            self.clear_transient_pane_state(tab.pane_id);
                            self.kill_and_remove_pane(tab.pane_id);
                        }
                        self.active_workspace =
                            self.active_workspace.min(self.workspaces.len() - 1);
                        if let Some(ref mut ed) = self.ui_state.editing_workspace {
                            if ed.ws_idx == idx {
                                self.ui_state.editing_workspace = None;
                            } else if ed.ws_idx > idx {
                                ed.ws_idx -= 1;
                            }
                        }
                        self.ui_state.tab_switcher = None;
                        self.ui_state.renaming_tab = None;
                        self.ui_state.dragging_tab = None;
                        self.save_current_snapshot();
                    }
                }
                UiAction::OpenInExplorer(dir) => {
                    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
                }
                UiAction::SelectTab(idx) => self.select_tab(idx),
                UiAction::CloseTab(idx) => self.close_tab(idx),
                UiAction::MoveTab { from, to } => {
                    self.move_tab_in_workspace(self.active_workspace, from, to)
                }
                UiAction::NewTab(shell_id) => self.new_tab(shell_id),
                UiAction::CommitTabSwitcher(tid) => self.commit_tab_switcher(Some(tid)),
                UiAction::CycleBackdrop => self.execute_palette_cmd(PaletteCmd::CycleBackdrop),
                UiAction::OpenFind => self.execute_palette_cmd(PaletteCmd::Find),
                UiAction::SearchQueryChanged {
                    query,
                    case_sensitive,
                } => self.refresh_search(query, case_sensitive),
                UiAction::SearchNext => self.step_search(true),
                UiAction::SearchPrev => self.step_search(false),
                UiAction::CloseFind => {
                    self.ui_state.show_find = false;
                    self.search_matches.clear();
                    self.search_active_idx = None;
                    self.search_version = self.search_version.wrapping_add(1);
                }
                UiAction::OpenPalette => {
                    self.ui_state.show_palette = true;
                    self.ui_state.palette_focus_pending = true;
                    self.ui_state.palette_query.clear();
                    self.ui_state.palette_selected = 0;
                }
                UiAction::ClosePalette => {
                    self.ui_state.show_palette = false;
                }
                UiAction::ExecutePalette(cmd) => self.execute_palette_cmd(cmd),
                UiAction::ToggleSettings => {
                    self.ui_state.show_settings = !self.ui_state.show_settings;
                    if self.ui_state.show_settings {
                        self.refresh_hook_statuses();
                    }
                }
                UiAction::ApplyTheme(name) => self.apply_theme_by_name(&name),
                UiAction::UpdateFontFamily(family) => {
                    self.config.font.family = family;
                }
                UiAction::UpdateFontSize(size) => {
                    self.config.font.size = size.clamp(9.0, 32.0);
                    self.base_font_size = self.config.font.size;
                }
                UiAction::UpdateLineHeight(lh) => {
                    self.config.font.line_height = lh.clamp(1.0, 1.8);
                }
                UiAction::UpdateBackgroundOpacity(op) => {
                    self.config.appearance.background_opacity = op.clamp(0.60, 1.0);
                }
                UiAction::UpdatePadding { x, y } => {
                    self.config.appearance.padding_x = x.clamp(0.0, 40.0);
                    self.config.appearance.padding_y = y.clamp(0.0, 40.0);
                }
                UiAction::SetCursorStyle(style) => {
                    self.config.appearance.cursor_style = style;
                    self.reset_cursor_blink();
                }
                UiAction::ToggleCursorBlink => {
                    self.config.appearance.cursor_blink = !self.config.appearance.cursor_blink;
                    self.reset_cursor_blink();
                }
                UiAction::ToggleCopyOnSelect => {
                    self.config.general.copy_on_select = !self.config.general.copy_on_select;
                }
                UiAction::ToggleRestoreSnapshot => {
                    self.config.general.restore_snapshot = !self.config.general.restore_snapshot;
                }
                UiAction::SetLanguage(lang) => self.set_language(lang),
                UiAction::SaveConfig => self.save_config_now(),
                UiAction::ClearTerminal => self.execute_palette_cmd(PaletteCmd::ClearTerminal),
                UiAction::CopySelection => self.copy_selection(true),
                UiAction::PasteClipboard => self.paste_clipboard(),
                UiAction::CopyCwd => {
                    if let Some(pid) = self.active_pane_id() {
                        if let Some(rt) = self.panes.get(&pid) {
                            let cwd = rt.terminal.cwd().to_string_lossy().to_string();
                            let tr = i18n::strings(self.current_locale());
                            match write_clipboard_with_retry(&mut self.clipboard, &cwd) {
                                Ok(()) => self.ui_state.set_toast(tr.toast_copied_dir),
                                Err(err) => {
                                    warn!(%err, "Failed to copy directory to clipboard");
                                    self.ui_state.set_error_toast(tr.toast_copy_failed);
                                }
                            }
                        }
                    }
                }
                UiAction::JumpToBottom => self.execute_palette_cmd(PaletteCmd::JumpToBottom),
                UiAction::ZoomReset => self.adjust_zoom(self.base_font_size),
                UiAction::WindowDrag => {
                    if let Some(gpu) = &self.gpu {
                        let _ = gpu.window.drag_window();
                    }
                }
                UiAction::WindowToggleMaximize => {
                    if let Some(gpu) = &self.gpu {
                        gpu.window.set_maximized(!gpu.window.is_maximized());
                    }
                }
                UiAction::WindowMinimize => {
                    if let Some(gpu) = &self.gpu {
                        gpu.window.set_minimized(true);
                    }
                }
                UiAction::WindowClose => {
                    self.flush_snapshot_sync();
                    event_loop.exit();
                }
            }
        }
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }

    fn handle_shortcut(&mut self, key: &Key, egui_wants_kb: bool) -> bool {
        let ctrl = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();

        if matches!(key, Key::Named(NamedKey::F2)) {
            self.ui_state.show_palette = !self.ui_state.show_palette;
            self.ui_state.palette_focus_pending = self.ui_state.show_palette;
            self.ui_state.palette_query.clear();
            self.ui_state.palette_selected = 0;
            return true;
        }

        // Do not steal typing or copy/paste shortcuts while egui owns keyboard focus.
        if egui_wants_kb {
            return false;
        }

        if ctrl && shift {
            if let Key::Character(c) = key {
                match c.to_ascii_lowercase().as_str() {
                    "n" => {
                        self.open_new_workspace_modal();
                        return true;
                    }
                    "t" => {
                        self.new_tab(None);
                        return true;
                    }
                    "w" => {
                        if let Some(idx) = self
                            .workspaces
                            .get(self.active_workspace)
                            .map(|w| w.active_tab)
                        {
                            self.close_tab(idx);
                        }
                        return true;
                    }
                    "f" => {
                        self.ui_state.show_find = true;
                        self.ui_state.find_focus_pending = true;
                        return true;
                    }
                    "p" => {
                        self.ui_state.show_palette = true;
                        self.ui_state.palette_focus_pending = true;
                        self.ui_state.palette_query.clear();
                        self.ui_state.palette_selected = 0;
                        return true;
                    }
                    "c" => {
                        self.copy_selection(true);
                        return true;
                    }
                    "v" => {
                        self.paste_clipboard();
                        return true;
                    }
                    _ => {}
                }
            }
        }

        if shift && !ctrl && !alt && matches!(key, Key::Named(NamedKey::Insert)) {
            self.paste_clipboard();
            return true;
        }

        if ctrl && !alt && !shift {
            if matches!(key, Key::Named(NamedKey::Insert)) {
                self.copy_selection(true);
                return true;
            }
            if let Key::Character(c) = key {
                let s = c.to_ascii_lowercase();
                // Smart Ctrl+C: copy if selection exists, otherwise let PTY receive SIGINT (0x03).
                if s == "c" {
                    let has_sel = self
                        .active_pane_id()
                        .and_then(|pid| self.panes.get(&pid))
                        .is_some_and(|rt| rt.terminal.has_selection());
                    if has_sel {
                        self.copy_selection(true);
                        return true;
                    }
                    return false;
                }
                if s == "v" {
                    self.paste_clipboard();
                    return true;
                }
                if let Some(digit) = s.chars().next().and_then(|ch| ch.to_digit(10)) {
                    if (1..=9).contains(&digit) {
                        let idx = (digit - 1) as usize;
                        self.select_tab(idx);
                        return true;
                    }
                }
                match s.as_str() {
                    "," => {
                        self.ui_state.show_settings = !self.ui_state.show_settings;
                        if self.ui_state.show_settings {
                            self.refresh_hook_statuses();
                        }
                        return true;
                    }
                    "b" => {
                        self.config.general.show_sidebar = !self.config.general.show_sidebar;
                        return true;
                    }
                    "=" | "+" => {
                        self.adjust_zoom(self.config.font.size + 1.0);
                        return true;
                    }
                    "-" => {
                        self.adjust_zoom(self.config.font.size - 1.0);
                        return true;
                    }
                    "0" => {
                        self.adjust_zoom(self.base_font_size);
                        return true;
                    }
                    _ => {}
                }
            }
            if matches!(key, Key::Named(NamedKey::Tab)) {
                self.step_tab_switcher(true);
                return true;
            }
        }

        if ctrl && shift && matches!(key, Key::Named(NamedKey::Tab)) {
            self.step_tab_switcher(false);
            return true;
        }

        false
    }

    fn copy_selection(&mut self, clear_selection: bool) {
        let Some(pid) = self.active_pane_id() else {
            return;
        };
        let Some(text) = self.panes.get(&pid).and_then(|rt| rt.terminal.selected_text()) else {
            return;
        };
        let tr = i18n::strings(self.current_locale());
        match write_clipboard_with_retry(&mut self.clipboard, &text) {
            Ok(()) => {
                if clear_selection {
                    if let Some(rt) = self.panes.get(&pid) {
                        rt.terminal.clear_selection();
                    }
                }
                self.ui_state.set_toast(tr.toast_copied);
            }
            Err(err) => {
                warn!(%err, "Failed to copy selection to clipboard");
                self.ui_state.set_error_toast(tr.toast_copy_failed);
            }
        }
    }

    fn paste_clipboard(&mut self) {
        if self.clipboard.is_none() {
            self.clipboard = Clipboard::new().ok();
        }
        let Some(cb) = &mut self.clipboard else {
            return;
        };
        let Ok(text) = cb.get_text() else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let Some(pid) = self.active_pane_id() else {
            return;
        };
        let Some(rt) = self.panes.get_mut(&pid) else {
            return;
        };
        let bytes = encode_paste(&text, rt.terminal.mode());
        let _ = self.pty.write(rt.session_id, &bytes);
        rt.activity.lock().on_user_text(&text);
        self.reset_cursor_blink();
        self.sync_agent_bg_worker();
    }

    fn pane_cell_at(&self, pane_id: PaneId, px: f32, py: f32) -> Option<(usize, usize, Side)> {
        let rect = self.last_term_viewport_phys;
        let gpu = self.gpu.as_ref()?;
        let scale = gpu.window.scale_factor() as f32;
        let metrics = gpu.term_renderer.metrics();
        let pad_x = self.config.appearance.padding_x * scale;
        let pad_y = self.config.appearance.padding_y * scale;
        let rt = self.panes.get(&pane_id)?;
        let max_col = rt.last_cols.saturating_sub(1);
        let max_row = rt.last_rows.saturating_sub(1);
        let rel_x = px - rect.x - pad_x;
        let rel_y = py - rect.y - pad_y;
        let (col, side) = if rel_x < 0.0 {
            (0, Side::Left)
        } else if rel_x >= rt.last_cols as f32 * metrics.width {
            (max_col, Side::Right)
        } else {
            let fx = rel_x / metrics.width;
            let col = (fx.floor() as usize).min(max_col);
            let side = if fx.fract() < 0.5 {
                Side::Left
            } else {
                Side::Right
            };
            (col, side)
        };
        let row = ((rel_y / metrics.height).floor().max(0.0) as usize).min(max_row);
        Some((col, row, side))
    }

    fn borderless_resize_direction(&self, px: f32, py: f32) -> Option<ResizeDirection> {
        let gpu = self.gpu.as_ref()?;
        if gpu.window.is_maximized() {
            return None;
        }
        let size = gpu.window.inner_size();
        let w = size.width as f32;
        let h = size.height as f32;
        let edge = 5.0 * gpu.window.scale_factor() as f32;
        let left = px < edge;
        let right = px > w - edge;
        let top = py < edge;
        let bottom = py > h - edge;
        match (left, right, top, bottom) {
            (true, _, true, _) => Some(ResizeDirection::NorthWest),
            (_, true, true, _) => Some(ResizeDirection::NorthEast),
            (true, _, _, true) => Some(ResizeDirection::SouthWest),
            (_, true, _, true) => Some(ResizeDirection::SouthEast),
            (true, _, _, _) => Some(ResizeDirection::West),
            (_, true, _, _) => Some(ResizeDirection::East),
            (_, _, true, _) => Some(ResizeDirection::North),
            (_, _, _, true) => Some(ResizeDirection::South),
            _ => None,
        }
    }

    fn refresh_hovered_link(&mut self) -> bool {
        let next = if self.modifiers.control_key()
            && !self.egui_wants_pointer
            && self
                .last_term_viewport_phys
                .contains(self.cursor_pos_phys.0, self.cursor_pos_phys.1)
        {
            self.active_pane_id().and_then(|pid| {
                let (col, row, _) =
                    self.pane_cell_at(pid, self.cursor_pos_phys.0, self.cursor_pos_phys.1)?;
                self.panes.get(&pid)?.terminal.link_at(col, row)
            })
        } else {
            None
        };
        if next != self.hovered_link {
            self.hovered_link = next;
            true
        } else {
            false
        }
    }

    fn update_cursor_icon(&mut self) {
        let (px, py) = self.cursor_pos_phys;
        let desired = if let Some(dir) = self.borderless_resize_direction(px, py) {
            match dir {
                ResizeDirection::West | ResizeDirection::East => CursorIcon::EwResize,
                ResizeDirection::North | ResizeDirection::South => CursorIcon::NsResize,
                ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::NwseResize,
                ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::NeswResize,
            }
        } else if self.hovered_link.is_some() {
            CursorIcon::Pointer
        } else if self.hovered_scrollbar_pane.is_some() || self.dragging_scrollbar.is_some() {
            CursorIcon::Default
        } else if !self.egui_wants_pointer && self.last_term_viewport_phys.contains(px, py) {
            CursorIcon::Text
        } else {
            CursorIcon::Default
        };

        if desired != self.last_cursor_icon {
            self.last_cursor_icon = desired;
            if let Some(gpu) = &self.gpu {
                gpu.window.set_cursor(desired);
            }
        }
    }

    fn sync_tab_titles(&mut self) {
        let renaming = self
            .ui_state
            .renaming_tab
            .as_ref()
            .map(|r| (r.ws_idx, r.tab_idx));
        let mut cancel_rename = false;
        for (ws_idx, ws) in self.workspaces.iter_mut().enumerate() {
            for (tab_idx, tab) in ws.tabs.iter_mut().enumerate() {
                if let Some(rt) = self.panes.get_mut(&tab.pane_id) {
                    let (is_agent, session_or_prompt, agent_label, suggested) = {
                        let act = rt.activity.lock();
                        let is_agent = act.is_agent_active();
                        if is_agent {
                            (
                                true,
                                act.session_title()
                                    .or(act.prompt_fallback_title())
                                    .map(ToOwned::to_owned),
                                act.agent_label().map(ToOwned::to_owned),
                                None,
                            )
                        } else {
                            (false, None, None, act.suggested_title().map(ToOwned::to_owned))
                        }
                    };
                    if is_agent {
                        if renaming == Some((ws_idx, tab_idx)) {
                            cancel_rename = true;
                        }
                        let next = session_or_prompt
                            .or_else(|| meaningful_osc_title(&rt.terminal.title()))
                            .or(agent_label)
                            .unwrap_or_else(|| rt.shell_name.clone());
                        if !next.is_empty() && tab.title != next {
                            tab.title = next;
                        }
                        rt.last_agent_active = true;
                    } else {
                        if tab.custom_title.is_none() {
                            let next = suggested
                                .or_else(|| meaningful_osc_title(&rt.terminal.title()))
                                .unwrap_or_else(|| rt.shell_name.clone());
                            if !next.is_empty() && tab.title != next {
                                tab.title = next;
                            }
                        }
                        rt.last_agent_active = false;
                    }
                }
            }
        }
        if cancel_rename {
            self.ui_state.renaming_tab = None;
        }
    }

    fn build_workspace_tabs_meta(&self, tr: &i18n::Strings) -> Vec<Vec<TabDisplayMeta>> {
        self.workspaces
            .iter()
            .map(|ws| {
                let effective_titles: Vec<(String, bool)> = ws
                    .tabs
                    .iter()
                    .map(|tab| {
                        let is_agent = self
                            .panes
                            .get(&tab.pane_id)
                            .is_some_and(|rt| rt.activity.lock().is_agent_active());
                        let title = if is_agent {
                            tab.title.clone()
                        } else {
                            tab.display_title().to_string()
                        };
                        (title, is_agent)
                    })
                    .collect();

                let mut counts: HashMap<String, usize> = HashMap::new();
                for (title, _) in &effective_titles {
                    *counts.entry(title.clone()).or_insert(0) += 1;
                }
                let mut seen: HashMap<String, usize> = HashMap::new();
                ws.tabs
                    .iter()
                    .zip(effective_titles)
                    .map(|(tab, (base, is_agent))| {
                        let total = counts.get(&base).copied().unwrap_or(1);
                        let occ = {
                            let e = seen.entry(base.clone()).or_insert(0);
                            *e += 1;
                            *e
                        };
                        let display_title = if total > 1 && occ > 1 {
                            format!("{base} #{occ}")
                        } else {
                            base.clone()
                        };

                        let (shell_kind, agent_state, unread_attention, exited, subtitle) =
                            if let Some(rt) = self.panes.get(&tab.pane_id) {
                                let shell_short = short_shell_label(rt.shell_kind);
                                let (state, agent_lbl_opt, active_cmd_opt) = {
                                    let act = rt.activity.lock();
                                    (
                                        act.state(),
                                        act.agent_label().map(ToOwned::to_owned),
                                        act.active_command().map(ToOwned::to_owned),
                                    )
                                };
                                let sub = if rt.exited {
                                    format!("{shell_short} · {}", tr.tab_exited)
                                } else if is_agent {
                                    let agent_lbl = agent_lbl_opt.as_deref().unwrap_or("agy");
                                    format!("{agent_lbl} · {}", agent_state_label(state, tr))
                                } else {
                                    let dir_name = compact_dir_name(&rt.terminal.cwd());
                                    if let Some(cmd) = active_cmd_opt {
                                        if cmd != base {
                                            format!("{shell_short} · {cmd}")
                                        } else {
                                            format!("{shell_short} · {dir_name}")
                                        }
                                    } else {
                                        format!("{shell_short} · {dir_name}")
                                    }
                                };
                                (
                                    rt.shell_kind,
                                    state,
                                    rt.unread_attention,
                                    rt.exited,
                                    sub,
                                )
                            } else {
                                (
                                    ShellKind::Cmd,
                                    AgentState::Idle,
                                    false,
                                    false,
                                    "cmd".to_string(),
                                )
                            };

                        TabDisplayMeta {
                            display_title,
                            subtitle,
                            shell_kind,
                            is_agent,
                            agent_state,
                            unread_attention,
                            exited,
                            can_rename: !is_agent,
                            has_custom_title: !is_agent && tab.custom_title.is_some(),
                        }
                    })
                    .collect()
            })
            .collect()
    }

    fn configured_cursor_shape(&self) -> CursorShapeSnapshot {
        match self.config.appearance.cursor_style {
            CursorStyleConfig::Beam => CursorShapeSnapshot::Beam,
            CursorStyleConfig::Block => CursorShapeSnapshot::Block,
            CursorStyleConfig::Underline => CursorShapeSnapshot::Underline,
        }
    }

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        self.sync_tab_titles();

        let (surface_size, scale) = match &self.gpu {
            Some(g) => (
                [g.surface_config.width, g.surface_config.height],
                g.window.scale_factor() as f32,
            ),
            None => return,
        };
        if surface_size[0] == 0 || surface_size[1] == 0 {
            return;
        }

        let active_pane = self.active_pane_id();
        let (active_shell_kind, active_cwd_str, active_offset) = active_pane
            .and_then(|pid| self.panes.get(&pid))
            .map(|rt| {
                (
                    rt.shell_kind,
                    rt.terminal.cwd().to_string_lossy().to_string(),
                    rt.last_display_offset,
                )
            })
            .unwrap_or_else(|| (ShellKind::Cmd, String::new(), 0));
        let config_path_str = if self.opts.demo_sample {
            r"%APPDATA%\aeterm\config.toml".to_string()
        } else {
            self.config_manager.config_path.to_string_lossy().to_string()
        };

        let active_locale = self.current_locale();
        let active_language = self.config.general.language;
        let tr = i18n::strings(active_locale);
        let workspace_tabs_meta = self.build_workspace_tabs_meta(tr);
        let pending_workspace_tabs: Vec<usize> = self
            .workspaces
            .iter()
            .map(|ws| {
                self.pending_restore_tabs
                    .get(&ws.id)
                    .map_or(0, |(tabs, _)| tabs.len())
            })
            .collect();
        let agy_hook_status = self.agy_hook_status;
        let codex_hook_status = self.codex_hook_status;

        let cursor_override = Some(self.configured_cursor_shape());
        let cursor_visible_now = if self.config.appearance.cursor_blink && self.window_focused {
            self.cursor_blink_visible
        } else {
            true
        };

        let active_has_selection = active_pane
            .and_then(|pid| self.panes.get(&pid))
            .is_some_and(|rt| rt.terminal.has_selection());

        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };

        gpu.term_renderer
            .update_font(self.config.font.clone(), scale);

        let raw_input = gpu.egui_state.take_egui_input(&gpu.window);
        let maximized = gpu.window.is_maximized();
        let mut ui_out = None;
        let mut full_output = gpu.egui_ctx.run_ui(raw_input, |ui| {
            ui_out = Some(draw_chrome(
                ui,
                &mut self.ui_state,
                UiFrameInput {
                    workspaces: &self.workspaces,
                    active_workspace: self.active_workspace,
                    shells: &self.shells,
                    available_mono_fonts: &gpu.available_mono_fonts,
                    show_sidebar: self.config.general.show_sidebar,
                    sidebar_width: self.config.general.sidebar_width,
                    backdrop: self.config.appearance.backdrop,
                    background_opacity: self.config.appearance.background_opacity,
                    restore_snapshot: self.config.general.restore_snapshot,
                    maximized,
                    active_shell_kind,
                    workspace_tabs_meta: &workspace_tabs_meta,
                    pending_workspace_tabs: &pending_workspace_tabs,
                    active_cwd: &active_cwd_str,
                    active_display_offset: active_offset,
                    config_path: &config_path_str,
                    theme: &self.config.appearance.theme,
                    font_family: &self.config.font.family,
                    font_size: self.config.font.size,
                    base_font_size: self.base_font_size,
                    line_height: self.config.font.line_height,
                    padding_x: self.config.appearance.padding_x,
                    padding_y: self.config.appearance.padding_y,
                    cursor_style: self.config.appearance.cursor_style,
                    cursor_blink: self.config.appearance.cursor_blink,
                    has_selection: active_has_selection,
                    copy_on_select: self.config.general.copy_on_select,
                    agy_hook_status,
                    codex_hook_status,
                    language: active_language,
                    locale: active_locale,
                },
            ));
        });
        let ui_out = ui_out.expect("egui frame output produced");
        self.egui_wants_pointer = ui_out.egui_wants_pointer;
        let ime_owner = if full_output.platform_output.ime.is_some() {
            ImeOwner::EguiText
        } else if ui_out.egui_wants_keyboard {
            ImeOwner::EguiModal
        } else {
            ImeOwner::Terminal
        };
        let ime_transition = self.ime.transition_owner(ime_owner, active_pane);
        if ime_transition.interrupt_os_composition {
            gpu.window.set_ime_allowed(false);
            gpu.window.set_ime_allowed(true);
            self.ime.mark_ime_allowed(true);
        }
        if ime_transition.suppress_egui_ime_disable {
            // Prevent egui-winit from calling window.set_ime_allowed(false) when leaving a TextEdit.
            gpu.egui_state.set_allow_ime(false);
        }
        gpu.egui_state
            .handle_platform_output(&gpu.window, full_output.platform_output);
        if ime_owner == ImeOwner::Terminal {
            self.ime.ensure_ime_allowed(&gpu.window);
        }

        let term_vp_phys = Rect::new(
            ui_out.terminal_viewport_logical.x * scale,
            ui_out.terminal_viewport_logical.y * scale,
            ui_out.terminal_viewport_logical.width * scale,
            ui_out.terminal_viewport_logical.height * scale,
        );
        self.last_term_viewport_phys = term_vp_phys;

        let pane_rects: Vec<(PaneId, Rect)> = active_pane
            .map(|pid| vec![(pid, term_vp_phys)])
            .unwrap_or_default();

        let metrics = gpu.term_renderer.metrics();
        let pad_x = self.config.appearance.padding_x * scale;
        let pad_y = self.config.appearance.padding_y * scale;

        for (pid, rect) in &pane_rects {
            let cols = (((rect.width - pad_x * 2.0).max(metrics.width * 2.0)) / metrics.width)
                .floor() as usize;
            let rows = (((rect.height - pad_y * 2.0).max(metrics.height * 2.0)) / metrics.height)
                .floor() as usize;
            let cols = cols.max(2);
            let rows = rows.max(2);
            if let Some(rt) = self.panes.get_mut(pid) {
                if rt.last_cols != cols || rt.last_rows != rows {
                    rt.last_cols = cols;
                    rt.last_rows = rows;
                    rt.terminal.resize(cols, rows);
                    if !self.opts.demo_sample {
                        let _ = self.pty.resize(rt.session_id, cols as u16, rows as u16);
                    }
                    if self.initialized_viewport_once && !self.opts.smoke_test {
                        self.ui_state.show_resize_hud(cols, rows);
                    }
                }
            }
        }
        self.initialized_viewport_once = true;

        let scrollbar_active_now = self
            .last_scroll_activity_at
            .is_some_and(|t| t.elapsed() < SCROLLBAR_ACTIVE_WINDOW);
        let mut prepared_meta: Vec<(PaneId, Rect, u64, CursorSnapshotRef)> =
            Vec::with_capacity(pane_rects.len());
        for (pid, rect) in &pane_rects {
            if let Some(rt) = self.panes.get_mut(pid) {
                let current_gen = rt.terminal.generation();
                if rt.cached_snapshot_gen != current_gen
                    || rt.cached_snapshot_theme_ver != self.theme_version
                {
                    rt.terminal
                        .snapshot_into(&self.resolved_palette, &mut rt.cached_snapshot);
                    rt.cached_snapshot_gen = current_gen;
                    rt.cached_snapshot_theme_ver = self.theme_version;
                    rt.last_history_size = rt.cached_snapshot.history_size;
                    rt.last_display_offset = rt.cached_snapshot.display_offset;
                }
                prepared_meta.push((
                    *pid,
                    *rect,
                    current_gen,
                    CursorSnapshotRef {
                        cursor: rt.cached_snapshot.cursor,
                        rows: rt.cached_snapshot.rows,
                    },
                ));
            }
        }

        if ime_owner == ImeOwner::Terminal {
            if let Some((_, rect, _, cref)) = prepared_meta
                .iter()
                .find(|(pid, _, _, _)| Some(*pid) == active_pane)
            {
                self.ime.sync_cursor_area(
                    &gpu.window,
                    *rect,
                    pad_x,
                    pad_y,
                    cref.cursor,
                    cref.rows,
                    metrics,
                );
            }
        }

        let preedit = if ime_owner == ImeOwner::Terminal {
            self.ime.active_preedit()
        } else {
            None
        };

        let render_inputs: Vec<PaneRenderInput<'_>> = prepared_meta
            .iter()
            .filter_map(|(pid, rect, snap_gen, _)| {
                let rt = self.panes.get(pid)?;
                let is_focused = Some(*pid) == active_pane;
                Some(PaneRenderInput {
                    rect: *rect,
                    snapshot: &rt.cached_snapshot,
                    snapshot_generation: *snap_gen,
                    focused: is_focused,
                    padding_x: pad_x,
                    padding_y: pad_y,
                    preedit: if is_focused { preedit } else { None },
                    cursor_style_override: cursor_override,
                    cursor_blink_visible: cursor_visible_now,
                    search_matches: if is_focused { &self.search_matches } else { &[] },
                    search_version: self.search_version,
                    active_search_match: if is_focused {
                        self.search_active_idx
                    } else {
                        None
                    },
                    hovered_link: if is_focused {
                        self.hovered_link
                            .as_ref()
                            .map(|l| (l.line, l.start_col, l.end_col))
                    } else {
                        None
                    },
                    scrollbar_hover: self.hovered_scrollbar_pane == Some(*pid)
                        || self
                            .dragging_scrollbar
                            .is_some_and(|d| d.pane_id == *pid),
                    scrollbar_active: is_focused && scrollbar_active_now,
                    scale_factor: scale,
                })
            })
            .collect();

        gpu.term_renderer.prepare(
            &gpu.device,
            &gpu.queue,
            surface_size,
            &self.resolved_palette,
            self.config.appearance.background_opacity,
            &render_inputs,
        );

        let paint_jobs = gpu
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        let screen_desc = ScreenDescriptor {
            size_in_pixels: surface_size,
            pixels_per_point: full_output.pixels_per_point,
        };
        for (id, deltas) in full_output.textures_delta.set.drain() {
            for delta in &deltas {
                gpu.egui_renderer
                    .update_texture(&gpu.device, &gpu.queue, id, delta);
            }
        }
        let textures_to_free = std::mem::take(&mut full_output.textures_delta.free);
        full_output.textures_delta.clear();

        let bg_rgb = self.config.appearance.theme.background_rgb();
        let clear_alpha =
            if matches!(self.config.appearance.backdrop, aeterm_core::BackdropMode::None) {
                1.0
            } else {
                self.config.appearance.background_opacity.clamp(0.0, 1.0) as f64
            };
        let clear_color = wgpu::Color {
            r: bg_rgb[0] as f64 / 255.0 * clear_alpha,
            g: bg_rgb[1] as f64 / 255.0 * clear_alpha,
            b: bg_rgb[2] as f64 / 255.0 * clear_alpha,
            a: clear_alpha,
        };

        let is_final_smoke_frame = self.opts.smoke_test
            && if self.opts.dump_frame.is_some() && !self.opts.demo_sample {
                self.smoke_frames + 1 >= 6 && self.started_at.elapsed() >= Duration::from_millis(750)
            } else {
                self.smoke_frames + 1 >= 3
            };
        let should_dump = self.opts.dump_frame.is_some() && is_final_smoke_frame;

        if should_dump {
            if let Some(dump_path) = self.opts.dump_frame.clone() {
                if let Err(err) = render_and_dump_png(
                    gpu,
                    surface_size,
                    clear_color,
                    &paint_jobs,
                    &screen_desc,
                    &dump_path,
                ) {
                    warn!(path = %dump_path.display(), %err, "Failed to dump frame PNG");
                } else {
                    info!(path = %dump_path.display(), "Dumped verification frame PNG");
                }
            }
        }

        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                gpu.surface.configure(&gpu.device, &gpu.surface_config);
                return;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => {
                return;
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aeterm-frame-encoder"),
            });

        gpu.egui_renderer.update_buffers(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &paint_jobs,
            &screen_desc,
        );

        render_passes(
            &mut encoder,
            &view,
            surface_size,
            clear_color,
            &gpu.term_renderer,
            &gpu.egui_renderer,
            &paint_jobs,
            &screen_desc,
        );

        for id in &textures_to_free {
            gpu.egui_renderer.free_texture(id);
        }

        gpu.queue.submit(std::iter::once(encoder.finish()));
        gpu.queue.present(frame);

        self.handle_ui_actions(ui_out.actions, event_loop);

        if self.opts.smoke_test {
            self.smoke_frames += 1;
            if is_final_smoke_frame {
                self.flush_snapshot_sync();
                println!(
                    "AETERM_SMOKE_TEST_OK frames={} shells={} workspaces={} panes={} font={}",
                    self.smoke_frames,
                    self.shells.len(),
                    self.workspaces.len(),
                    self.panes.len(),
                    self.gpu
                        .as_ref()
                        .and_then(|g| g.term_renderer.resolved_primary_font())
                        .unwrap_or("unknown")
                );
                event_loop.exit();
            } else if let Some(gpu) = &self.gpu {
                gpu.window.request_redraw();
            }
        }
    }
}

impl ApplicationHandler<AppEvent> for AetermApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        let app_icon = load_app_icon();
        let attrs = WindowAttributes::default()
            .with_title("aeterm")
            .with_decorations(false)
            .with_transparent(true)
            .with_window_icon(app_icon.clone())
            .with_taskbar_icon(app_icon)
            .with_inner_size(LogicalSize::new(1280.0, 780.0))
            .with_min_inner_size(LogicalSize::new(560.0, 360.0));
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("create main winit window"),
        );
        window.set_ime_allowed(true);
        self.ime.mark_ime_allowed(true);
        apply_win11_backdrop(&window, self.config.appearance.backdrop);

        let gpu = match init_gpu(Arc::clone(&window), &self.config) {
            Ok(g) => g,
            Err(err) => {
                error!(%err, "GPU initialization failed");
                event_loop.exit();
                return;
            }
        };
        self.gpu = Some(gpu);
        self.init_workspaces();
        if let Some(g) = &self.gpu {
            g.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.opts.smoke_test {
            if let Some(g) = &self.gpu {
                g.window.request_redraw();
            }
            return;
        }
        let now = Instant::now();
        let mut next_deadline: Option<Instant> = None;

        if let (Some(pid), Some(due)) = (self.selecting_pane, self.next_autoscroll_at) {
            if now >= due {
                let bounds = self.gpu.as_ref().map(|gpu| {
                    let rect = self.last_term_viewport_phys;
                    let scale = gpu.window.scale_factor() as f32;
                    let cell_h = gpu.term_renderer.metrics().height;
                    let pad_y = self.config.appearance.padding_y * scale;
                    (rect, pad_y, cell_h)
                });
                let mut still_outside = false;
                if let Some((rect, pad_y, cell_h)) = bounds {
                    let (_, py) = self.cursor_pos_phys;
                    let top = rect.y + pad_y;
                    let bottom = rect.y + rect.height - pad_y;
                    let cell_hit = self.pane_cell_at(pid, self.cursor_pos_phys.0, py);
                    if let (Some((col, _, side)), Some(rt)) = (cell_hit, self.panes.get(&pid)) {
                        if py < top {
                            let lines = (((top - py) / cell_h).ceil() as i32).clamp(1, 4);
                            rt.terminal.scroll_display(lines);
                            rt.terminal.update_selection(col, 0, side);
                            still_outside = true;
                        } else if py > bottom {
                            let lines = (((py - bottom) / cell_h).ceil() as i32).clamp(1, 4);
                            rt.terminal.scroll_display(-lines);
                            rt.terminal
                                .update_selection(col, rt.last_rows.saturating_sub(1), side);
                            still_outside = true;
                        }
                    }
                }
                if still_outside {
                    self.next_autoscroll_at = Some(now + AUTOSCROLL_INTERVAL);
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                } else {
                    self.next_autoscroll_at = None;
                }
            }
            if let Some(d) = self.next_autoscroll_at {
                next_deadline = Some(next_deadline.map_or(d, |cur| cur.min(d)));
            }
        }

        if self.config.appearance.cursor_blink && self.window_focused {
            if now >= self.next_cursor_toggle {
                self.cursor_blink_visible = !self.cursor_blink_visible;
                self.next_cursor_toggle = now + CURSOR_BLINK_INTERVAL;
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            }
            next_deadline = Some(
                next_deadline.map_or(self.next_cursor_toggle, |cur| cur.min(self.next_cursor_toggle)),
            );
        }

        // Schedule auto-dismiss redraws for transient floating capsules.
        for (at, ttl) in [
            (
                self.ui_state.status_toast.as_ref().map(|(_, t)| *t),
                Duration::from_millis(2650),
            ),
            (
                self.ui_state.zoom_hud.as_ref().map(|(_, _, t)| *t),
                Duration::from_millis(1250),
            ),
            (
                self.ui_state.resize_hud.as_ref().map(|(_, _, t)| *t),
                Duration::from_millis(950),
            ),
        ] {
            if let Some(start) = at {
                let due = start + ttl;
                if now >= due {
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                } else {
                    next_deadline = Some(next_deadline.map_or(due, |cur| cur.min(due)));
                }
            }
        }

        // Exact silence timeout scheduling (replaces unconditional 350ms polling).
        if !self.opts.demo_sample {
            let mut silence_changed = false;
            let mut earliest_silence: Option<Instant> = None;
            let pane_ids: Vec<PaneId> = self.panes.keys().copied().collect();
            for pid in pane_ids {
                let due = if let Some(rt) = self.panes.get(&pid) {
                    let mut act = rt.activity.lock();
                    if let Some(d) = act.next_silence_deadline() {
                        if now >= d {
                            act.tick(now);
                            None
                        } else {
                            Some(d)
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(d) = due {
                    earliest_silence = Some(earliest_silence.map_or(d, |cur| cur.min(d)));
                }
                if self.update_pane_attention(pid) {
                    silence_changed = true;
                }
            }
            if silence_changed {
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            }
            if let Some(d) = earliest_silence {
                next_deadline = Some(next_deadline.map_or(d, |cur| cur.min(d)));
            }
        }

        // Fade out active scrollbar cleanly when SCROLLBAR_ACTIVE_WINDOW expires.
        if let Some(t) = self.last_scroll_activity_at {
            let due = t + SCROLLBAR_ACTIVE_WINDOW;
            if now >= due {
                self.last_scroll_activity_at = None;
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            } else {
                next_deadline = Some(next_deadline.map_or(due, |cur| cur.min(due)));
            }
        }

        // Debounced background snapshot persistence.
        if let Some(dirty_at) = self.snapshot_dirty_since {
            let due = dirty_at + SNAPSHOT_DEBOUNCE_INTERVAL;
            if now >= due {
                self.dispatch_snapshot_async();
            } else {
                next_deadline = Some(next_deadline.map_or(due, |cur| cur.min(due)));
            }
        }

        let any_running = self
            .panes
            .values()
            .any(|rt| rt.last_state == AgentState::Running);
        let minimized = self
            .gpu
            .as_ref()
            .is_some_and(|g| g.window.is_minimized().unwrap_or(false));
        if any_running && !minimized {
            let due = *self
                .next_running_pulse
                .get_or_insert(now + RUNNING_PULSE_INTERVAL);
            if now >= due {
                let next_p = now + RUNNING_PULSE_INTERVAL;
                self.next_running_pulse = Some(next_p);
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
                next_deadline = Some(next_deadline.map_or(next_p, |cur| cur.min(next_p)));
            } else {
                next_deadline = Some(next_deadline.map_or(due, |cur| cur.min(due)));
            }
        } else {
            self.next_running_pulse = None;
        }

        if let Some(deadline) = next_deadline {
            event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::PtyBatchReady => {
                self.pty_wakeup_pending.store(false, Ordering::Release);
                let active_pane = self.active_pane_id();
                let mut need_redraw = false;
                let mut need_agent_sync = false;
                let pane_ids: Vec<PaneId> = self.panes.keys().copied().collect();
                for pid in pane_ids {
                    let was_dirty = self
                        .panes
                        .get(&pid)
                        .is_some_and(|rt| rt.output_dirty.swap(false, Ordering::AcqRel));
                    if !was_dirty {
                        continue;
                    }
                    let state_changed = self.update_pane_attention(pid);
                    let (agent_changed, title_changed) = if let Some(rt) = self.panes.get_mut(&pid)
                    {
                        let agent_active = rt.activity.lock().is_agent_active();
                        let a_chg = agent_active != rt.last_agent_active;
                        if a_chg {
                            rt.last_agent_active = agent_active;
                            need_agent_sync = true;
                        }
                        let mut t_chg = false;
                        if Some(pid) != active_pane {
                            let live = rt.terminal.title();
                            if live != rt.last_raw_osc_title {
                                rt.last_raw_osc_title = live;
                                t_chg = true;
                            }
                        }
                        (a_chg, t_chg)
                    } else {
                        (false, false)
                    };
                    if Some(pid) == active_pane {
                        need_redraw = true;
                        self.reset_cursor_blink();
                    } else if state_changed || agent_changed || title_changed {
                        need_redraw = true;
                    }
                }
                if need_agent_sync {
                    self.sync_agent_bg_worker();
                }
                if need_redraw {
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                }
            }
            AppEvent::HookEvents(events) => {
                if self.apply_hook_events(events) {
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                }
            }
            AppEvent::AgentMetadataUpdates(updates) => {
                if self.apply_metadata_updates(updates) {
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                }
            }
            AppEvent::WslShellsDiscovered(wsls) => {
                let mut added = false;
                for prof in wsls {
                    if !self.shells.iter().any(|s| s.id == prof.id) {
                        self.shells.push(prof);
                        added = true;
                    }
                }
                if added && self.ui_state.show_settings {
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                }
            }
            AppEvent::PtyExited(sid, code) => {
                if let Some(&pid) = self.session_to_pane.get(&sid) {
                    if code == Some(0) {
                        if let Some((ws_idx, tab_idx)) = self.find_tab_location_by_pane(pid) {
                            self.close_tab_in_workspace(ws_idx, tab_idx);
                        }
                    } else if let Some(rt) = self.panes.get_mut(&pid) {
                        rt.exited = true;
                        let msg = format!(
                            "\r\n\x1b[2m[process exited with code {:?}]\x1b[0m\r\n",
                            code.unwrap_or(0)
                        );
                        rt.terminal.advance(msg.as_bytes());
                    }
                    self.sync_agent_bg_worker();
                }
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            }
            AppEvent::PtyWakeup => {
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            }
            AppEvent::ConfigReloaded(new_cfg) => {
                let new_cfg = *new_cfg;
                let backdrop_changed =
                    new_cfg.appearance.backdrop != self.config.appearance.backdrop;
                self.resolved_palette = new_cfg.appearance.theme.resolved_palette();
                self.theme_version = self.theme_version.wrapping_add(1);
                self.base_font_size = new_cfg.font.size;
                self.config = new_cfg;
                if let Some(g) = &self.gpu {
                    apply_egui_theme(&g.egui_ctx, &self.config.appearance.theme);
                    if backdrop_changed {
                        apply_win11_backdrop(&g.window, self.config.appearance.backdrop);
                    }
                    g.window.request_redraw();
                }
                self.ui_state
                    .set_toast(i18n::strings(self.current_locale()).toast_config_reloaded);
            }
            AppEvent::FolderPicked(Some(path)) => {
                if let Some(ref mut ed) = self.ui_state.editing_workspace {
                    ed.root_dir = path.to_string_lossy().to_string();
                    ed.error = None;
                    if ed.name.trim().is_empty() {
                        ed.name = infer_workspace_name(&path);
                    }
                } else {
                    self.ui_state.new_ws_dir = path.to_string_lossy().to_string();
                    self.ui_state.new_ws_error = None;
                    if !self.ui_state.new_ws_name_edited
                        || self.ui_state.new_ws_name.trim().is_empty()
                    {
                        self.ui_state.new_ws_name = infer_workspace_name(&path);
                    }
                }
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            }
            AppEvent::FolderPicked(None) => {}
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if let WindowEvent::ModifiersChanged(m) = &event {
            self.modifiers = m.state();
            if !self.modifiers.control_key() && self.ui_state.tab_switcher.is_some() {
                self.commit_tab_switcher(None);
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            }
            if self.refresh_hovered_link() {
                self.update_cursor_icon();
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            }
        }
        if let WindowEvent::Focused(focused) = event {
            self.window_focused = focused;
            if !focused {
                self.cancel_terminal_ime();
                self.selecting_pane = None;
                self.dragging_scrollbar = None;
                self.scroll_accum_y = 0.0;
                self.next_autoscroll_at = None;
                self.tui_mouse_pressed_pane = None;
                self.ui_state.tab_switcher = None;
                self.hovered_link = None;
            } else {
                self.ime.invalidate_cursor_area();
            }
            self.reset_cursor_blink();
            if let Some(g) = &self.gpu {
                g.window.request_redraw();
            }
        }

        if let WindowEvent::KeyboardInput {
            event: ref key_ev,
            is_synthetic,
            ..
        } = event
        {
            if !(is_synthetic && key_ev.state == ElementState::Pressed) {
                if key_ev.state == ElementState::Pressed && self.ui_state.tab_switcher.is_some() {
                    let handled = match &key_ev.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            self.ui_state.tab_switcher = None;
                            true
                        }
                        Key::Named(NamedKey::Enter) => {
                            self.commit_tab_switcher(None);
                            true
                        }
                        Key::Named(NamedKey::Tab) => {
                            self.step_tab_switcher(!self.modifiers.shift_key());
                            true
                        }
                        Key::Named(NamedKey::ArrowDown) => {
                            self.step_tab_switcher(true);
                            true
                        }
                        Key::Named(NamedKey::ArrowUp) => {
                            self.step_tab_switcher(false);
                            true
                        }
                        _ => false,
                    };
                    if handled {
                        if let Some(g) = &self.gpu {
                            g.window.request_redraw();
                        }
                        return;
                    }
                }

                let egui_wants_kb_now = self.egui_wants_keyboard_now();
                let is_ime_key = matches!(key_ev.logical_key, Key::Named(NamedKey::Process))
                    || (!egui_wants_kb_now && self.ime.is_composing());
                if !is_ime_key
                    && key_ev.state == ElementState::Pressed
                    && self.handle_shortcut(&key_ev.logical_key, egui_wants_kb_now)
                {
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                    return;
                }
            }
        }

        // Only forward keyboard/IME events to egui when a keyboard-capable egui surface
        // is active, preventing Tab/Arrow keys (e.g. `agy /` completion) from triggering
        // egui widget focus navigation and hijacking terminal input.
        let forward_to_egui = match &event {
            WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_) => self.egui_wants_keyboard_now(),
            _ => true,
        };
        let (egui_consumed, egui_wants_kb) = if forward_to_egui {
            if let Some(gpu) = self.gpu.as_mut() {
                let resp = gpu.egui_state.on_window_event(&gpu.window, &event);
                if resp.repaint {
                    gpu.window.request_redraw();
                }
                (resp.consumed, self.egui_wants_keyboard_now())
            } else {
                (false, false)
            }
        } else {
            (false, false)
        };

        match event {
            WindowEvent::CloseRequested => {
                self.flush_snapshot_sync();
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    if new_size.width > 0 && new_size.height > 0 {
                        gpu.surface_config.width = new_size.width;
                        gpu.surface_config.height = new_size.height;
                        gpu.surface.configure(&gpu.device, &gpu.surface_config);
                        gpu.window.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame(event_loop);
            }
            WindowEvent::Ime(ime_ev) => {
                if !egui_wants_kb {
                    match ime_ev {
                        Ime::Preedit(text, cursor) => {
                            if !text.is_empty() && !self.ime.is_composing() {
                                if let Some(pid) = self.active_pane_id() {
                                    if let Some(rt) = self.panes.get(&pid) {
                                        rt.terminal.clear_selection();
                                        rt.terminal.scroll_to_bottom();
                                    }
                                }
                            }
                            self.ime.set_preedit(text, cursor);
                            self.reset_cursor_blink();
                        }
                        Ime::Commit(text) => {
                            self.ime.clear();
                            if !text.is_empty() {
                                if let Some(pid) = self.active_pane_id() {
                                    if let Some(rt) = self.panes.get_mut(&pid) {
                                        rt.terminal.clear_selection();
                                        rt.terminal.scroll_to_bottom();
                                        let _ = self.pty.write(rt.session_id, text.as_bytes());
                                        rt.activity.lock().on_user_text(&text);
                                        self.reset_cursor_blink();
                                        self.sync_agent_bg_worker();
                                    }
                                }
                            }
                        }
                        Ime::Disabled => self.ime.clear(),
                        Ime::Enabled => self.ime.invalidate_cursor_area(),
                    }
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let px = position.x as f32;
                let py = position.y as f32;
                self.cursor_pos_phys = (px, py);

                if let Some(sb) = self.dragging_scrollbar {
                    let target_offset = scrollbar_offset_from_thumb_y(
                        py - sb.grab_offset_in_thumb,
                        sb.track_top,
                        sb.track_h,
                        sb.thumb_h,
                        sb.history_size,
                    );
                    if let Some(rt) = self.panes.get(&sb.pane_id) {
                        rt.terminal.scroll_to_offset(target_offset);
                    }
                    self.last_scroll_activity_at = Some(Instant::now());
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                    return;
                }

                // Track DPI-scaled scrollbar hover zone shifted inward from the resize edge.
                let prev_hover = self.hovered_scrollbar_pane;
                let r = self.last_term_viewport_phys;
                let scale = self
                    .gpu
                    .as_ref()
                    .map(|g| g.window.scale_factor() as f32)
                    .unwrap_or(1.0);
                self.hovered_scrollbar_pane = self.active_pane_id().filter(|pid| {
                    self.panes.get(pid).is_some_and(|rt| {
                        if rt.last_history_size == 0 || !r.contains(px, py) {
                            return false;
                        }
                        let geom = compute_scrollbar_geometry(
                            r,
                            rt.last_rows,
                            rt.last_history_size,
                            rt.last_display_offset,
                            scale,
                        );
                        px >= geom.hit_left && px <= geom.hit_right
                    })
                });
                if prev_hover != self.hovered_scrollbar_pane {
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                }

                if let Some(pid) = self.selecting_pane {
                    if let Some((col, row, side)) = self.pane_cell_at(pid, px, py) {
                        if let Some(rt) = self.panes.get(&pid) {
                            rt.terminal.update_selection(col, row, side);
                        }
                        if let Some(g) = &self.gpu {
                            g.window.request_redraw();
                        }
                    }
                    let outside_vertical = self.gpu.as_ref().map(|gpu| {
                        let rect = self.last_term_viewport_phys;
                        let pad_y =
                            self.config.appearance.padding_y * gpu.window.scale_factor() as f32;
                        py < rect.y + pad_y || py > rect.y + rect.height - pad_y
                    });
                    if outside_vertical == Some(true) {
                        self.next_autoscroll_at
                            .get_or_insert_with(|| Instant::now() + AUTOSCROLL_INTERVAL);
                    } else {
                        self.next_autoscroll_at = None;
                    }
                } else if let Some((pid, btn)) = self.tui_mouse_pressed_pane {
                    if let Some((col, row, _)) = self.pane_cell_at(pid, px, py) {
                        if let Some(rt) = self.panes.get(&pid) {
                            let mode = rt.terminal.mode();
                            if mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
                                if let Some(bytes) =
                                    encode_mouse_event(btn + 32, col, row, true, mode)
                                {
                                    let _ = self.pty.write(rt.session_id, &bytes);
                                }
                            }
                        }
                    }
                }

                if self.refresh_hovered_link() {
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                }
                self.update_cursor_icon();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (px, py) = self.cursor_pos_phys;
                if button == MouseButton::Left && state == ElementState::Pressed {
                    // Prioritize overlay scrollbar grab over borderless window resize edge.
                    if !egui_consumed
                        && self.ui_state.renaming_tab.is_none()
                        && self.ui_state.renaming_ws.is_none()
                        && self.ui_state.context_menu_pos.is_none()
                    {
                        if let Some(pid) = self.hovered_scrollbar_pane {
                            let rect = self.last_term_viewport_phys;
                            let scale = self
                                .gpu
                                .as_ref()
                                .map(|g| g.window.scale_factor() as f32)
                                .unwrap_or(1.0);
                            if let Some(rt) = self.panes.get(&pid) {
                                let geom = compute_scrollbar_geometry(
                                    rect,
                                    rt.last_rows,
                                    rt.last_history_size,
                                    rt.last_display_offset,
                                    scale,
                                );
                                let grab_offset_in_thumb = if py >= geom.thumb_y
                                    && py <= geom.thumb_y + geom.thumb_h
                                {
                                    py - geom.thumb_y
                                } else {
                                    let half = geom.thumb_h * 0.5;
                                    let target_offset = scrollbar_offset_from_thumb_y(
                                        py - half,
                                        geom.track_top,
                                        geom.track_h,
                                        geom.thumb_h,
                                        rt.last_history_size,
                                    );
                                    rt.terminal.scroll_to_offset(target_offset);
                                    half
                                };
                                self.dragging_scrollbar = Some(ActiveScrollbarDrag {
                                    pane_id: pid,
                                    track_top: geom.track_top,
                                    track_h: geom.track_h,
                                    thumb_h: geom.thumb_h,
                                    grab_offset_in_thumb,
                                    history_size: rt.last_history_size,
                                });
                                self.last_scroll_activity_at = Some(Instant::now());
                                if let Some(g) = &self.gpu {
                                    g.window.request_redraw();
                                }
                                return;
                            }
                        }
                    }
                    if let Some(dir) = self.borderless_resize_direction(px, py) {
                        if let Some(gpu) = &self.gpu {
                            let _ = gpu.window.drag_resize_window(dir);
                        }
                        return;
                    }
                }
                if state == ElementState::Released {
                    self.dragging_scrollbar = None;
                    self.next_autoscroll_at = None;
                    if button == MouseButton::Left {
                        if let Some((pid, btn)) = self.tui_mouse_pressed_pane.take() {
                            if let Some((col, row, _)) = self.pane_cell_at(pid, px, py) {
                                if let Some(rt) = self.panes.get(&pid) {
                                    if let Some(bytes) = encode_mouse_event(
                                        btn,
                                        col,
                                        row,
                                        false,
                                        rt.terminal.mode(),
                                    ) {
                                        let _ = self.pty.write(rt.session_id, &bytes);
                                    }
                                }
                            }
                        }
                        if let Some(pid) = self.selecting_pane.take() {
                            let has_sel = self
                                .panes
                                .get(&pid)
                                .is_some_and(|rt| rt.terminal.has_selection());
                            if !has_sel {
                                if let Some(rt) = self.panes.get(&pid) {
                                    rt.terminal.clear_selection();
                                }
                            } else if self.config.general.copy_on_select {
                                self.copy_selection(false);
                            }
                            if let Some(g) = &self.gpu {
                                g.window.request_redraw();
                            }
                        }
                    }
                    return;
                }
                if button == MouseButton::Left
                    && (self.ui_state.renaming_tab.is_some()
                        || self.ui_state.renaming_ws.is_some())
                {
                    // Clicking outside the inline rename box should commit via lost_focus()
                    // without starting a stray terminal selection.
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                    return;
                }
                if egui_consumed {
                    return;
                }
                if button == MouseButton::Left && self.ui_state.context_menu_pos.is_some() {
                    self.ui_state.context_menu_pos = None;
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                    return;
                }

                if button == MouseButton::Left {
                    if self.modifiers.control_key() {
                        if let Some(link) = self.hovered_link.clone() {
                            let tr = i18n::strings(self.current_locale());
                            match open_link_target(&link.target, tr) {
                                Ok(msg) => self.ui_state.set_toast(msg),
                                Err(err) => {
                                    warn!(%err, "Failed to open link target");
                                    self.ui_state.set_error_toast(tr.toast_open_failed);
                                }
                            }
                            if let Some(g) = &self.gpu {
                                g.window.request_redraw();
                            }
                            return;
                        }
                    }

                    // Detect single/double/triple-click selection on the active terminal
                    if self.last_term_viewport_phys.contains(px, py) {
                        if let Some(pid) = self.active_pane_id() {
                            let now = Instant::now();
                            let click_count = match &self.last_click {
                                Some(prev)
                                    if prev.pane_id == pid
                                        && now.duration_since(prev.at) <= MULTI_CLICK_WINDOW
                                        && (prev.pos.0 - px).abs() <= MULTI_CLICK_DIST
                                        && (prev.pos.1 - py).abs() <= MULTI_CLICK_DIST =>
                                {
                                    (prev.count % 3) + 1
                                }
                                _ => 1,
                            };
                            self.last_click = Some(LastClick {
                                at: now,
                                pos: (px, py),
                                count: click_count,
                                pane_id: pid,
                            });
                            let sel_type = match click_count {
                                2 => SelectionType::Semantic,
                                3 => SelectionType::Lines,
                                _ if self.modifiers.alt_key() => SelectionType::Block,
                                _ => SelectionType::Simple,
                            };

                            if let Some((col, row, side)) = self.pane_cell_at(pid, px, py) {
                                if let Some(rt) = self.panes.get(&pid) {
                                    let mode = rt.terminal.mode();
                                    let tui_mouse_mode = mode.intersects(
                                        TermMode::MOUSE_REPORT_CLICK
                                            | TermMode::MOUSE_MOTION
                                            | TermMode::MOUSE_DRAG,
                                    );
                                    if tui_mouse_mode && !self.modifiers.shift_key() {
                                        if let Some(bytes) =
                                            encode_mouse_event(0, col, row, true, mode)
                                        {
                                            let _ = self.pty.write(rt.session_id, &bytes);
                                        }
                                        self.tui_mouse_pressed_pane = Some((pid, 0));
                                    } else {
                                        rt.terminal.start_selection(col, row, sel_type, side);
                                        self.selecting_pane = Some(pid);
                                    }
                                }
                            }
                            if let Some(g) = &self.gpu {
                                g.window.request_redraw();
                            }
                        }
                    }
                } else if button == MouseButton::Right {
                    if let Some(gpu) = &self.gpu {
                        let scale = gpu.window.scale_factor() as f32;
                        if self.last_term_viewport_phys.contains(px, py) {
                            self.ui_state.context_menu_pos =
                                Some(egui::pos2(px / scale, py / scale));
                            gpu.window.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.modifiers.control_key() && !self.egui_wants_pointer {
                    let y = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => (p.y / 24.0) as f32,
                    };
                    if y.abs() > 0.1 {
                        let step = if y > 0.0 { 1.0 } else { -1.0 };
                        self.adjust_zoom(self.config.font.size + step);
                        if let Some(g) = &self.gpu {
                            g.window.request_redraw();
                        }
                    }
                    return;
                }
                let (px, py) = self.cursor_pos_phys;
                if egui_consumed || !self.last_term_viewport_phys.contains(px, py) {
                    return;
                }
                let wheel_lines = self.config.general.wheel_scroll_lines.clamp(1, 20);
                let cell_h = self
                    .gpu
                    .as_ref()
                    .map(|g| g.term_renderer.metrics().height)
                    .unwrap_or(18.0)
                    .max(8.0);
                let delta_lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * (wheel_lines as f32),
                    MouseScrollDelta::PixelDelta(p) => (p.y as f32) / cell_h,
                };
                let lines = accumulate_scroll_lines(&mut self.scroll_accum_y, delta_lines);
                if lines != 0 {
                    if let Some(pid) = self.active_pane_id() {
                        let cell_pos = self
                            .pane_cell_at(pid, px, py)
                            .map(|(c, r, _)| (c, r))
                            .unwrap_or((0, 0));
                        if let Some(rt) = self.panes.get(&pid) {
                            let mode = rt.terminal.mode();
                            match route_wheel_scroll(
                                lines,
                                wheel_lines,
                                mode,
                                self.modifiers.shift_key(),
                            ) {
                                WheelRoute::MouseWheel { up, steps } => {
                                    let btn = if up { 64 } else { 65 };
                                    if let Some(bytes) = encode_mouse_event(
                                        btn,
                                        cell_pos.0,
                                        cell_pos.1,
                                        true,
                                        mode,
                                    ) {
                                        for _ in 0..steps {
                                            let _ = self.pty.write(rt.session_id, &bytes);
                                        }
                                    }
                                }
                                WheelRoute::AlternateScroll(n) => {
                                    let bytes = encode_alternate_scroll(n, mode);
                                    if !bytes.is_empty() {
                                        let _ = self.pty.write(rt.session_id, &bytes);
                                    }
                                }
                                WheelRoute::LocalScrollback(n) => {
                                    rt.terminal.scroll_display(n);
                                    self.last_scroll_activity_at = Some(Instant::now());
                                }
                            }
                        }
                    }
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput {
                event: key_ev,
                is_synthetic,
                ..
            } => {
                if egui_wants_kb
                    || key_ev.state != ElementState::Pressed
                    || is_synthetic
                    || matches!(key_ev.logical_key, Key::Named(NamedKey::Process))
                    || self.ime.is_composing()
                {
                    return;
                }
                let Some(pid) = self.active_pane_id() else {
                    return;
                };
                let Some(rt) = self.panes.get_mut(&pid) else {
                    return;
                };
                let mods = Modifiers {
                    ctrl: self.modifiers.control_key(),
                    alt: self.modifiers.alt_key(),
                    shift: self.modifiers.shift_key(),
                };
                if mods.shift && !mods.ctrl && !mods.alt {
                    let page_lines = rt.last_rows.saturating_sub(1).max(1) as i32;
                    let handled = match &key_ev.logical_key {
                        Key::Named(NamedKey::PageUp) => {
                            rt.terminal.scroll_display(page_lines);
                            true
                        }
                        Key::Named(NamedKey::PageDown) => {
                            rt.terminal.scroll_display(-page_lines);
                            true
                        }
                        Key::Named(NamedKey::Home) => {
                            rt.terminal.scroll_to_top();
                            true
                        }
                        Key::Named(NamedKey::End) => {
                            rt.terminal.scroll_to_bottom();
                            true
                        }
                        _ => false,
                    };
                    if handled {
                        self.last_scroll_activity_at = Some(Instant::now());
                        if let Some(g) = &self.gpu {
                            g.window.request_redraw();
                        }
                        return;
                    }
                }
                if let Some(input) = map_winit_key(&key_ev.logical_key, mods) {
                    if let Some(bytes) = encode_key(input.clone(), mods, rt.terminal.mode()) {
                        rt.terminal.clear_selection();
                        rt.terminal.scroll_to_bottom();
                        let _ = self.pty.write(rt.session_id, &bytes);
                        let mut agent_maybe_changed = false;
                        {
                            let mut act = rt.activity.lock();
                            let was_agent = act.is_agent_active();
                            match input {
                                KeyInput::Enter => act.on_user_submit(),
                                KeyInput::Backspace => act.on_user_backspace(),
                                KeyInput::Char('c') | KeyInput::Char('u') if mods.ctrl => {
                                    act.on_user_cancel();
                                }
                                KeyInput::Char(ch) if !mods.ctrl && !mods.alt => {
                                    let mut buf = [0u8; 4];
                                    act.on_user_text(ch.encode_utf8(&mut buf));
                                }
                                KeyInput::Text(ref s) if !mods.ctrl && !mods.alt => {
                                    act.on_user_text(s);
                                }
                                _ => {}
                            }
                            if act.is_agent_active() != was_agent
                                || matches!(input, KeyInput::Enter)
                            {
                                agent_maybe_changed = true;
                            }
                        }
                        if agent_maybe_changed {
                            self.sync_agent_bg_worker();
                        }
                        self.reset_cursor_blink();
                    }
                }
            }
            _ => {}
        }
    }
}

struct CursorSnapshotRef {
    cursor: aeterm_core::CursorSnapshot,
    rows: usize,
}

fn accumulate_scroll_lines(accum: &mut f32, delta_lines: f32) -> i32 {
    if delta_lines == 0.0 {
        return 0;
    }
    if *accum != 0.0 && accum.signum() != delta_lines.signum() {
        *accum = 0.0;
    }
    *accum += delta_lines;
    let whole = accum.trunc() as i32;
    *accum -= whole as f32;
    whole
}

fn route_wheel_scroll(
    lines: i32,
    wheel_scroll_lines: usize,
    mode: TermMode,
    shift_bypass: bool,
) -> WheelRoute {
    let mouse_reporting = mode.intersects(
        TermMode::MOUSE_REPORT_CLICK | TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION,
    );
    if mouse_reporting && !shift_bypass {
        let steps = ((lines.unsigned_abs() as usize) / wheel_scroll_lines.max(1)).clamp(1, 12);
        WheelRoute::MouseWheel {
            up: lines > 0,
            steps,
        }
    } else if mode.contains(TermMode::ALT_SCREEN)
        && mode.contains(TermMode::ALTERNATE_SCROLL)
        && !shift_bypass
    {
        WheelRoute::AlternateScroll(lines)
    } else {
        WheelRoute::LocalScrollback(lines)
    }
}

fn compute_scrollbar_geometry(
    rect: Rect,
    rows: usize,
    history_size: usize,
    display_offset: usize,
    scale: f32,
) -> ScrollbarGeometry {
    let scale = scale.max(1.0);
    let margin_y = 6.0 * scale;
    let track_top = rect.y + margin_y;
    let track_h = (rect.height - 2.0 * margin_y).max(16.0 * scale);
    let total = (history_size + rows).max(1) as f32;
    let thumb_h = ((rows as f32 / total) * track_h).clamp(28.0 * scale, track_h);
    let ratio = display_offset as f32 / history_size.max(1) as f32;
    let thumb_y = track_top + (1.0 - ratio) * (track_h - thumb_h);
    ScrollbarGeometry {
        track_top,
        track_h,
        thumb_y,
        thumb_h,
        hit_left: rect.x + rect.width - 20.0 * scale,
        hit_right: rect.x + rect.width - 2.0 * scale,
    }
}

fn scrollbar_offset_from_thumb_y(
    thumb_y: f32,
    track_top: f32,
    track_h: f32,
    thumb_h: f32,
    history_size: usize,
) -> usize {
    let travel = (track_h - thumb_h).max(0.0);
    if travel <= f32::EPSILON || history_size == 0 {
        return 0;
    }
    let ratio = 1.0 - ((thumb_y - track_top) / travel).clamp(0.0, 1.0);
    (ratio * history_size as f32).round() as usize
}

fn write_clipboard_with_retry(
    clipboard: &mut Option<Clipboard>,
    text: &str,
) -> std::result::Result<(), String> {
    let mut last_err = String::new();
    for attempt in 1..=5u64 {
        if clipboard.is_none() {
            match Clipboard::new() {
                Ok(cb) => *clipboard = Some(cb),
                Err(err) => {
                    last_err = err.to_string();
                    std::thread::sleep(Duration::from_millis(10 * attempt));
                    continue;
                }
            }
        }
        if let Some(cb) = clipboard.as_mut() {
            match cb.set_text(text) {
                Ok(()) => return Ok(()),
                Err(err) => {
                    last_err = err.to_string();
                    *clipboard = None;
                    std::thread::sleep(Duration::from_millis(10 * attempt));
                }
            }
        }
    }
    Err(last_err)
}

fn open_link_target(target: &LinkTarget, tr: &i18n::Strings) -> std::io::Result<&'static str> {
    match target {
        LinkTarget::Url(url) => {
            std::process::Command::new("explorer.exe").arg(url).spawn()?;
            Ok(tr.toast_opened_link)
        }
        LinkTarget::Path(path) => {
            if path.is_file() {
                std::process::Command::new("explorer.exe")
                    .arg(format!("/select,{}", path.display()))
                    .spawn()?;
                Ok(tr.toast_revealed_file)
            } else {
                std::process::Command::new("explorer.exe").arg(path).spawn()?;
                Ok(tr.toast_opened_folder)
            }
        }
    }
}

fn write_clipboard_transient(text: &str) -> std::result::Result<(), String> {
    let mut cb = Clipboard::new().ok();
    write_clipboard_with_retry(&mut cb, text)
}

fn load_app_icon() -> Option<Icon> {
    let decoder = png::Decoder::new(std::io::Cursor::new(APP_ICON_PNG));
    let mut reader = decoder.read_info().ok()?;
    let buf_size = reader.output_buffer_size()?;
    let mut buf = vec![0u8; buf_size];
    let info = reader.next_frame(&mut buf).ok()?;
    let src = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for chunk in src.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        }
        _ => return None,
    };
    Icon::from_rgba(rgba, info.width, info.height).ok()
}

fn egui_needs_keyboard_focus(
    any_modal_open: bool,
    tab_switcher_open: bool,
    context_menu_open: bool,
    find_focus_pending: bool,
    text_edit_focused: bool,
    any_popup_open: bool,
) -> bool {
    any_modal_open
        || tab_switcher_open
        || context_menu_open
        || find_focus_pending
        || text_edit_focused
        || any_popup_open
}

fn short_shell_label(kind: ShellKind) -> &'static str {
    match kind {
        ShellKind::Pwsh => "pwsh",
        ShellKind::WindowsPowerShell => "ps",
        ShellKind::Cmd => "cmd",
        ShellKind::GitBash => "bash",
        ShellKind::Wsl => "wsl",
        ShellKind::Custom => "sh",
    }
}

fn agent_state_label(state: AgentState, tr: &i18n::Strings) -> &'static str {
    match state {
        AgentState::Running => tr.state_running,
        AgentState::WaitingApproval => tr.state_waiting,
        AgentState::Completed => tr.state_completed,
        AgentState::Error => tr.state_error,
        AgentState::Idle => tr.state_idle,
    }
}

fn compact_dir_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            let raw = path.to_string_lossy();
            raw.trim_end_matches(['\\', '/']).to_string()
        })
}

fn meaningful_osc_title(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if (trimmed.contains('\\') || trimmed.contains('/')) && lower.ends_with(".exe") {
        return None;
    }
    if matches!(
        lower.as_str(),
        "powershell 7"
            | "windows powershell"
            | "command prompt"
            | "git bash"
            | "wsl"
            | "pwsh"
            | "pwsh.exe"
            | "powershell.exe"
            | "cmd.exe"
            | "bash.exe"
            | "wsl.exe"
            | "administrator: windows powershell"
            | "administrator: powershell 7"
            | "administrator: command prompt"
            | "管理员: windows powershell"
            | "管理员: powershell 7"
            | "管理员: 命令提示符"
    ) {
        return None;
    }
    Some(trimmed.to_string())
}

fn map_winit_key(key: &Key, mods: Modifiers) -> Option<KeyInput> {
    match key {
        Key::Named(NamedKey::Enter) => Some(KeyInput::Enter),
        Key::Named(NamedKey::Tab) => Some(KeyInput::Tab),
        Key::Named(NamedKey::Backspace) => Some(KeyInput::Backspace),
        Key::Named(NamedKey::Escape) => Some(KeyInput::Escape),
        Key::Named(NamedKey::Insert) => Some(KeyInput::Insert),
        Key::Named(NamedKey::Delete) => Some(KeyInput::Delete),
        Key::Named(NamedKey::Home) => Some(KeyInput::Home),
        Key::Named(NamedKey::End) => Some(KeyInput::End),
        Key::Named(NamedKey::PageUp) => Some(KeyInput::PageUp),
        Key::Named(NamedKey::PageDown) => Some(KeyInput::PageDown),
        Key::Named(NamedKey::ArrowUp) => Some(KeyInput::ArrowUp),
        Key::Named(NamedKey::ArrowDown) => Some(KeyInput::ArrowDown),
        Key::Named(NamedKey::ArrowLeft) => Some(KeyInput::ArrowLeft),
        Key::Named(NamedKey::ArrowRight) => Some(KeyInput::ArrowRight),
        Key::Named(NamedKey::Space) => Some(KeyInput::Char(' ')),
        Key::Named(NamedKey::F1) => Some(KeyInput::F(1)),
        Key::Named(NamedKey::F2) => Some(KeyInput::F(2)),
        Key::Named(NamedKey::F3) => Some(KeyInput::F(3)),
        Key::Named(NamedKey::F4) => Some(KeyInput::F(4)),
        Key::Named(NamedKey::F5) => Some(KeyInput::F(5)),
        Key::Named(NamedKey::F6) => Some(KeyInput::F(6)),
        Key::Named(NamedKey::F7) => Some(KeyInput::F(7)),
        Key::Named(NamedKey::F8) => Some(KeyInput::F(8)),
        Key::Named(NamedKey::F9) => Some(KeyInput::F(9)),
        Key::Named(NamedKey::F10) => Some(KeyInput::F(10)),
        Key::Named(NamedKey::F11) => Some(KeyInput::F(11)),
        Key::Named(NamedKey::F12) => Some(KeyInput::F(12)),
        Key::Character(s) => {
            if (mods.ctrl || mods.alt) && s.chars().count() == 1 {
                s.chars().next().map(KeyInput::Char)
            } else {
                Some(KeyInput::Text(s.to_string()))
            }
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_passes(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    surface_size: [u32; 2],
    clear_color: wgpu::Color,
    term_renderer: &TerminalRenderer,
    egui_renderer: &EguiRenderer,
    paint_jobs: &[egui::ClippedPrimitive],
    screen_desc: &ScreenDescriptor,
) {
    {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("aeterm-term-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear_color),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        term_renderer.render(&mut rpass);
    }

    {
        let mut rpass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aeterm-egui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        rpass.set_scissor_rect(0, 0, surface_size[0], surface_size[1]);
        egui_renderer.render(&mut rpass, paint_jobs, screen_desc);
    }
}

/// Renders the current frame into an offscreen `COPY_SRC` texture and saves it as a PNG.
fn render_and_dump_png(
    gpu: &mut GpuState,
    size: [u32; 2],
    clear_color: wgpu::Color,
    paint_jobs: &[egui::ClippedPrimitive],
    screen_desc: &ScreenDescriptor,
    path: &Path,
) -> Result<()> {
    let [w, h] = size;
    let format = gpu.surface_config.format;
    let offscreen = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("aeterm-dump-tex"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = offscreen.create_view(&wgpu::TextureViewDescriptor::default());

    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let unpadded = w * 4;
    let padded = unpadded.div_ceil(align) * align;
    let buf_size = (padded * h) as u64;
    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("aeterm-dump-buf"),
        size: buf_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("aeterm-dump-encoder"),
        });
    gpu.egui_renderer
        .update_buffers(&gpu.device, &gpu.queue, &mut encoder, paint_jobs, screen_desc);
    render_passes(
        &mut encoder,
        &view,
        size,
        clear_color,
        &gpu.term_renderer,
        &gpu.egui_renderer,
        paint_jobs,
        screen_desc,
    );
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &offscreen,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit(std::iter::once(encoder.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv()??;

    let mapped = slice.get_mapped_range()?;
    let is_bgra = matches!(
        format,
        TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb
    );
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for row in 0..h {
        let src = &mapped[(row * padded) as usize..(row * padded + unpadded) as usize];
        let dst = &mut rgba[(row * w * 4) as usize..((row + 1) * w * 4) as usize];
        for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            if is_bgra {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = 255;
            } else {
                d[0] = s[0];
                d[1] = s[1];
                d[2] = s[2];
                d[3] = 255;
            }
        }
    }
    drop(mapped);
    staging.unmap();

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header()?;
    writer.write_image_data(&rgba)?;
    Ok(())
}

fn inject_demo_sample(term: &TerminalSession) {
    let sample = concat!(
        "\x1b[38;5;110mPS C:\\Projects\\aeterm>\x1b[0m git status -sb\r\n",
        "\x1b[32m## main...origin/main\x1b[0m\r\n",
        " M crates/term-render/src/atlas.rs\r\n",
        " M crates/app/src/ui.rs\r\n",
        "\r\n",
        "\x1b[38;5;110mPS C:\\Projects\\aeterm>\x1b[0m cargo test --workspace --target x86_64-pc-windows-gnullvm\r\n",
        "\x1b[32m    Finished\x1b[0m `test` profile [unoptimized + debuginfo] target(s) in 1.84s\r\n",
        "     Running unittests src\\lib.rs (aeterm_core)\r\n",
        "test result: \x1b[32mok\x1b[0m. 12 passed; 0 failed; finished in 0.14s\r\n",
        "\r\n",
        "┌──────────────────────────┬──────────────┬───────────┐\r\n",
        "│ \x1b[1m组件 / Module\x1b[0m            │ \x1b[1m字体 / Font\x1b[0m  │ \x1b[1m状态\x1b[0m      │\r\n",
        "├──────────────────────────┼──────────────┼───────────┤\r\n",
        "│ aeterm-core              │ Cascadia Mono│ \x1b[32m● Ready\x1b[0m   │\r\n",
        "│ aeterm-render (GPU)      │ 微软雅黑 UI  │ \x1b[32m● 120fps\x1b[0m  │\r\n",
        "│ aeterm-agent-watch       │ codex / agy  │ \x1b[33m● Standby\x1b[0m │\r\n",
        "└──────────────────────────┴──────────────┴───────────┘\r\n",
        "\r\n",
        "\x1b[38;5;110mPS C:\\Projects\\aeterm>\x1b[0m echo \"Hello 世界! 0123456789 -> != ===\"\r\n",
        "Hello 世界! 0123456789 -> != ===\r\n",
        "\x1b[38;5;110mPS C:\\Projects\\aeterm>\x1b[0m \x1b[33magy\x1b[0m "
    );
    term.advance(sample.as_bytes());
}

fn init_gpu(window: Arc<Window>, config: &AppConfig) -> Result<GpuState> {
    let try_backend =
        |backends: wgpu::Backends| -> Result<(wgpu::Surface<'static>, wgpu::Adapter)> {
            let mut desc =
                wgpu::InstanceDescriptor::new_with_display_handle(Box::new(Arc::clone(&window)));
            desc.backends = backends;
            let instance = wgpu::Instance::new(desc);
            let surface = instance.create_surface(Arc::clone(&window))?;
            let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            }))?;
            Ok((surface, adapter))
        };

    let (surface, adapter) = try_backend(wgpu::Backends::DX12).or_else(|err| {
        warn!(%err, "DX12 adapter unavailable, falling back to all wgpu backends");
        try_backend(wgpu::Backends::all())
    })?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("aeterm-device"),
        ..Default::default()
    }))?;

    let caps = surface.get_capabilities(&adapter);
    let format: TextureFormat = caps
        .formats
        .iter()
        .copied()
        .find(|f| !f.is_srgb())
        .unwrap_or(caps.formats[0]);
    let alpha_mode = caps
        .alpha_modes
        .iter()
        .copied()
        .find(|m| {
            matches!(
                m,
                wgpu::CompositeAlphaMode::PreMultiplied | wgpu::CompositeAlphaMode::PostMultiplied
            )
        })
        .unwrap_or(caps.alpha_modes[0]);

    let size = window.inner_size();
    let surface_config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        color_space: wgpu::SurfaceColorSpace::Auto,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: wgpu::PresentMode::AutoVsync,
        alpha_mode,
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &surface_config);

    let scale = window.scale_factor() as f32;
    let term_renderer = TerminalRenderer::new(&device, format, config.font.clone(), scale);
    let available_mono_fonts = term_renderer.available_mono_fonts();

    let egui_ctx = egui::Context::default();
    configure_egui_fonts(&egui_ctx);
    apply_egui_theme(&egui_ctx, &config.appearance.theme);
    let egui_state = EguiWinitState::new(
        egui_ctx.clone(),
        egui::ViewportId::ROOT,
        &window,
        Some(scale),
        None,
        None,
    );
    let egui_renderer = EguiRenderer::new(&device, format, RendererOptions::default());

    info!(?format, ?alpha_mode, scale, fonts = available_mono_fonts.len(), "Initialized GPU pipeline");
    Ok(GpuState {
        window,
        surface,
        device,
        queue,
        surface_config,
        term_renderer,
        egui_ctx,
        egui_state,
        egui_renderer,
        available_mono_fonts,
    })
}

fn compose_startup_commands(init_command: Option<&str>, tab_command: Option<&str>) -> Vec<String> {
    let mut cmds = Vec::new();
    if let Some(cmd) = init_command.map(str::trim).filter(|s| !s.is_empty()) {
        cmds.push(cmd.to_string());
    }
    if let Some(cmd) = tab_command.map(str::trim).filter(|s| !s.is_empty()) {
        cmds.push(cmd.to_string());
    }
    cmds
}

fn build_session_env(
    extra_env: &[(String, String)],
    pane_id: &str,
    hook_dir: &str,
) -> Vec<(String, String)> {
    let mut env = Vec::with_capacity(extra_env.len() + 2);
    for (k, v) in extra_env {
        let key = k.trim();
        if key.is_empty()
            || key.eq_ignore_ascii_case(AETERM_PANE_ID_ENV)
            || key.eq_ignore_ascii_case(AETERM_HOOK_DIR_ENV)
        {
            continue;
        }
        env.push((key.to_string(), v.clone()));
    }
    // Internal Hook binding vars always take precedence over workspace env vars.
    env.push((AETERM_PANE_ID_ENV.to_string(), pane_id.to_string()));
    env.push((AETERM_HOOK_DIR_ENV.to_string(), hook_dir.to_string()));
    env
}

fn relative_or_abs_cwd(cwd: &Path, root_dir: &Path) -> Option<PathBuf> {
    if cwd == root_dir {
        return None;
    }
    match cwd.strip_prefix(root_dir) {
        Ok(rel) if !rel.as_os_str().is_empty() => Some(rel.to_path_buf()),
        _ => Some(cwd.to_path_buf()),
    }
}

fn move_workspace_vec(
    workspaces: &mut Vec<Workspace>,
    active_workspace: usize,
    from: usize,
    to: usize,
) -> Option<usize> {
    if from >= workspaces.len() || to >= workspaces.len() || from == to {
        return None;
    }
    let active_id = workspaces.get(active_workspace).map(|w| w.id);
    let item = workspaces.remove(from);
    workspaces.insert(to, item);
    let new_active = active_id
        .and_then(|id| workspaces.iter().position(|w| w.id == id))
        .unwrap_or(active_workspace.min(workspaces.len().saturating_sub(1)));
    Some(new_active)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egui_needs_keyboard_focus_only_for_keyboard_surfaces() {
        assert!(!egui_needs_keyboard_focus(
            false, false, false, false, false, false
        ));
        assert!(egui_needs_keyboard_focus(
            true, false, false, false, false, false
        ));
        assert!(egui_needs_keyboard_focus(
            false, true, false, false, false, false
        ));
        assert!(egui_needs_keyboard_focus(
            false, false, true, false, false, false
        ));
        assert!(egui_needs_keyboard_focus(
            false, false, false, true, false, false
        ));
        assert!(egui_needs_keyboard_focus(
            false, false, false, false, true, false
        ));
        assert!(egui_needs_keyboard_focus(
            false, false, false, false, false, true
        ));
    }

    #[test]
    fn embedded_app_icon_decodes_cleanly() {
        assert!(load_app_icon().is_some(), "embedded aeterm-icon.png should decode");
    }

    #[test]
    fn accumulate_scroll_lines_preserves_fractional_touchpad_deltas_and_reverses_immediately() {
        let mut accum = 0.0;
        assert_eq!(accumulate_scroll_lines(&mut accum, 0.35), 0);
        assert_eq!(accumulate_scroll_lines(&mut accum, 0.35), 0);
        assert_eq!(accumulate_scroll_lines(&mut accum, 0.45), 1);
        assert!((accum - 0.15).abs() < 1e-4);

        // Direction reversal clears stale positive remainder immediately.
        assert_eq!(accumulate_scroll_lines(&mut accum, -0.5), 0);
        assert!((accum + 0.5).abs() < 1e-4);
        assert_eq!(accumulate_scroll_lines(&mut accum, -0.6), -1);
        assert!((accum + 0.1).abs() < 1e-4);
    }

    #[test]
    fn route_wheel_scroll_handles_mouse_modes_alt_screen_and_shift_bypass() {
        assert_eq!(
            route_wheel_scroll(3, 3, TermMode::empty(), false),
            WheelRoute::LocalScrollback(3)
        );
        assert_eq!(
            route_wheel_scroll(6, 3, TermMode::MOUSE_DRAG, false),
            WheelRoute::MouseWheel { up: true, steps: 2 }
        );
        assert_eq!(
            route_wheel_scroll(-1, 3, TermMode::MOUSE_MOTION, false),
            WheelRoute::MouseWheel { up: false, steps: 1 }
        );
        assert_eq!(
            route_wheel_scroll(3, 3, TermMode::MOUSE_REPORT_CLICK, true),
            WheelRoute::LocalScrollback(3)
        );
        let alt_scroll = TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL;
        assert_eq!(
            route_wheel_scroll(2, 3, alt_scroll, false),
            WheelRoute::AlternateScroll(2)
        );
        assert_eq!(
            route_wheel_scroll(2, 3, alt_scroll, true),
            WheelRoute::LocalScrollback(2)
        );
    }

    #[test]
    fn scrollbar_geometry_supports_relative_thumb_drag_and_stays_inside_resize_edge() {
        let rect = Rect::new(200.0, 40.0, 800.0, 600.0);
        let scale = 1.5;
        let geom = compute_scrollbar_geometry(rect, 30, 300, 0, scale);
        assert!(geom.hit_right <= rect.x + rect.width - 2.0 * scale + 0.01);
        assert!(geom.hit_left < geom.hit_right);
        assert_eq!(
            scrollbar_offset_from_thumb_y(geom.thumb_y, geom.track_top, geom.track_h, geom.thumb_h, 300),
            0
        );
        assert_eq!(
            scrollbar_offset_from_thumb_y(geom.track_top, geom.track_top, geom.track_h, geom.thumb_h, 300),
            300
        );
    }

    #[test]
    fn local_shell_discovery_is_non_empty_and_fast() {
        let start = Instant::now();
        let shells = discover_local_shells();
        assert!(!shells.is_empty());
        assert!(shells.iter().any(|s| s.kind == ShellKind::Cmd));
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "local shell discovery should avoid slow external probes"
        );
    }

    #[test]
    fn compose_startup_commands_orders_init_before_tab_and_trims() {
        assert_eq!(
            compose_startup_commands(Some("  conda activate dev "), Some(" agy ")),
            vec!["conda activate dev", "agy"]
        );
        assert_eq!(
            compose_startup_commands(Some("   "), Some("npm run dev")),
            vec!["npm run dev"]
        );
        assert!(compose_startup_commands(None, Some("")).is_empty());
    }

    #[test]
    fn build_session_env_protects_internal_hook_variables() {
        let user = vec![
            ("RUST_LOG".into(), "info".into()),
            ("AETERM_PANE_ID".into(), "spoofed".into()),
            ("aeterm_hook_dir".into(), "spoofed-dir".into()),
            ("  ".into(), "empty-key".into()),
        ];
        let env = build_session_env(&user, "real-pane", r"C:\hooks");
        assert!(env.contains(&("RUST_LOG".into(), "info".into())));
        assert_eq!(
            env.iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case(AETERM_PANE_ID_ENV))
                .collect::<Vec<_>>(),
            vec![&(AETERM_PANE_ID_ENV.to_string(), "real-pane".to_string())]
        );
        assert_eq!(
            env.iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case(AETERM_HOOK_DIR_ENV))
                .collect::<Vec<_>>(),
            vec![&(AETERM_HOOK_DIR_ENV.to_string(), r"C:\hooks".to_string())]
        );
    }

    #[test]
    fn move_workspace_vec_tracks_active_workspace_index() {
        let w0 = Workspace::new_dormant("w0", PathBuf::from("a"));
        let w1 = Workspace::new_dormant("w1", PathBuf::from("b"));
        let w2 = Workspace::new_dormant("w2", PathBuf::from("c"));
        let id1 = w1.id;
        let mut list = vec![w0, w1, w2];

        let new_active = move_workspace_vec(&mut list, 1, 2, 0).expect("moved");
        assert_eq!(list[new_active].id, id1);
        assert_eq!(
            list.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(),
            vec!["w2", "w0", "w1"]
        );
        assert_eq!(move_workspace_vec(&mut list, new_active, 1, 1), None);
    }

    #[test]
    fn relative_or_abs_cwd_computes_clean_template_paths() {
        let root = Path::new(r"C:\Projects\aeterm");
        assert_eq!(relative_or_abs_cwd(root, root), None);
        assert_eq!(
            relative_or_abs_cwd(&root.join("crates/app"), root),
            Some(PathBuf::from("crates/app"))
        );
        assert_eq!(
            relative_or_abs_cwd(Path::new(r"D:\other"), root),
            Some(PathBuf::from(r"D:\other"))
        );
    }
}

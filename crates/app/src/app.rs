use crate::ime::TerminalImeState;
use crate::ui::{
    apply_egui_theme, configure_egui_fonts, draw_chrome, UiAction, UiFrameInput, UiState,
};
use crate::win11::apply_win11_backdrop;
use aeterm_core::{
    default_shell, discover_shells, encode_key, encode_mouse_sgr, encode_paste, load_snapshot,
    save_snapshot, AppConfig, ConfigManager, DividerHit, KeyInput, LocalConPtyProvider, Modifiers,
    NavDirection, PaneId, PaneSnapshot, Rect, SessionConfig, SessionEvent, SessionEventCallback,
    SessionId, SessionProvider, ShellProfile, SplitDirection, SplitNode, SplitNodeSnapshot, Tab,
    TabSnapshot, TerminalSession, Workspace, WorkspaceSnapshot,
};
use aeterm_core::snapshot::SingleWorkspaceSnapshot;
use aeterm_render::{PaneRenderInput, TerminalRenderer};
use alacritty_terminal::selection::SelectionType;
use alacritty_terminal::term::TermMode;
use anyhow::Result;
use arboard::Clipboard;
use egui_wgpu::wgpu::TextureFormat;
use egui_wgpu::{Renderer as EguiRenderer, RendererOptions, ScreenDescriptor};
use egui_winit::State as EguiWinitState;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{error, info, warn};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{ResizeDirection, Window, WindowAttributes, WindowId};

#[derive(Debug)]
pub enum AppEvent {
    PtyOutput(SessionId, Vec<u8>),
    PtyExited(SessionId, Option<i32>),
    PtyWakeup,
    ConfigReloaded(Box<AppConfig>),
}

struct PaneRuntime {
    session_id: SessionId,
    shell_id: String,
    shell_name: String,
    terminal: Arc<TerminalSession>,
    last_cols: usize,
    last_rows: usize,
    exited: bool,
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
}

#[derive(Clone)]
struct ActiveDividerDrag {
    direction: SplitDirection,
    path: Vec<bool>,
    container: Rect,
}

pub struct AetermApp {
    proxy: EventLoopProxy<AppEvent>,
    smoke_test: bool,
    smoke_frames: u32,
    config_manager: ConfigManager,
    config: AppConfig,
    shells: Vec<ShellProfile>,
    pty: Arc<LocalConPtyProvider>,
    workspaces: Vec<Workspace>,
    active_workspace: usize,
    panes: HashMap<PaneId, PaneRuntime>,
    session_to_pane: HashMap<SessionId, PaneId>,
    gpu: Option<GpuState>,
    ui_state: UiState,
    modifiers: ModifiersState,
    ime: TerminalImeState,
    last_term_viewport_phys: Rect,
    last_pane_rects: Vec<(PaneId, Rect)>,
    last_dividers: Vec<DividerHit>,
    dragging_divider: Option<ActiveDividerDrag>,
    selecting_pane: Option<PaneId>,
    cursor_pos_phys: (f32, f32),
    clipboard: Option<Clipboard>,
    base_font_size: f32,
}

impl AetermApp {
    pub fn new(proxy: EventLoopProxy<AppEvent>, smoke_test: bool) -> Self {
        let (mut config_manager, config) = ConfigManager::load_or_create();
        let reload_proxy = proxy.clone();
        config_manager.start_watching(Arc::new(move |cfg| {
            let _ = reload_proxy.send_event(AppEvent::ConfigReloaded(Box::new(cfg)));
        }));
        let shells = discover_shells();
        let base_font_size = config.font.size;

        Self {
            proxy,
            smoke_test,
            smoke_frames: 0,
            config_manager,
            config,
            shells,
            pty: Arc::new(LocalConPtyProvider::new()),
            workspaces: Vec::new(),
            active_workspace: 0,
            panes: HashMap::new(),
            session_to_pane: HashMap::new(),
            gpu: None,
            ui_state: UiState::default(),
            modifiers: ModifiersState::empty(),
            ime: TerminalImeState::default(),
            last_term_viewport_phys: Rect::new(0.0, 0.0, 800.0, 600.0),
            last_pane_rects: Vec::new(),
            last_dividers: Vec::new(),
            dragging_divider: None,
            selecting_pane: None,
            cursor_pos_phys: (0.0, 0.0),
            clipboard: Clipboard::new().ok(),
            base_font_size,
        }
    }

    fn init_workspaces(&mut self) {
        if !self.workspaces.is_empty() {
            return;
        }
        if !self.smoke_test && self.config.general.restore_snapshot {
            if let Some(snap) = load_snapshot(&self.config_manager.snapshot_path()) {
                self.restore_from_snapshot(snap);
                if !self.workspaces.is_empty() {
                    return;
                }
            }
        }
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let name = cwd
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Workspace".into());
        let shell = default_shell(&self.shells, self.config.general.default_shell.as_deref());
        let pane_id = self.spawn_pane(shell.clone(), cwd.clone(), &[], 100, 30);
        let tab = Tab::new(shell.name, pane_id);
        self.workspaces.push(Workspace::new(name, cwd, tab));
        self.active_workspace = 0;
    }

    fn restore_from_snapshot(&mut self, snap: WorkspaceSnapshot) {
        for ws_snap in snap.workspaces {
            let mut tabs = Vec::new();
            for tab_snap in ws_snap.tabs {
                let mut pane_map = HashMap::new();
                let root = self.rebuild_split_node(&tab_snap.root, &mut pane_map);
                let active_pane = pane_map
                    .get(&tab_snap.active_pane)
                    .copied()
                    .or_else(|| root.leaf_ids().into_iter().next());
                if let Some(ap) = active_pane {
                    tabs.push(Tab {
                        id: tab_snap.id,
                        title: tab_snap.title,
                        root,
                        active_pane: ap,
                    });
                }
            }
            if !tabs.is_empty() {
                let active_tab = ws_snap.active_tab.min(tabs.len() - 1);
                self.workspaces.push(Workspace {
                    id: ws_snap.id,
                    name: ws_snap.name,
                    root_dir: ws_snap.root_dir,
                    tabs,
                    active_tab,
                });
            }
        }
        if !self.workspaces.is_empty() {
            self.active_workspace = snap.active_workspace.min(self.workspaces.len() - 1);
        }
    }

    fn rebuild_split_node(
        &mut self,
        node: &SplitNodeSnapshot,
        id_map: &mut HashMap<PaneId, PaneId>,
    ) -> SplitNode {
        match node {
            SplitNodeSnapshot::Leaf(ps) => {
                let shell = default_shell(&self.shells, Some(ps.shell_id.as_str()));
                let cwd = if ps.cwd.exists() {
                    ps.cwd.clone()
                } else {
                    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                };
                let new_id = self.spawn_pane(shell, cwd, &ps.scrollback_tail, 100, 30);
                id_map.insert(ps.id, new_id);
                SplitNode::Leaf(new_id)
            }
            SplitNodeSnapshot::Split {
                direction,
                ratio,
                first,
                second,
            } => SplitNode::Split {
                direction: *direction,
                ratio: *ratio,
                first: Box::new(self.rebuild_split_node(first, id_map)),
                second: Box::new(self.rebuild_split_node(second, id_map)),
            },
        }
    }

    fn spawn_pane(
        &mut self,
        shell: ShellProfile,
        cwd: PathBuf,
        preview_lines: &[String],
        cols: usize,
        rows: usize,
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
            if let Ok(mut cb) = Clipboard::new() {
                let _ = cb.set_text(text);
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

        let mut cfg = SessionConfig::new(&shell.program, cols as u16, rows as u16);
        cfg.args = shell.args.clone();
        cfg.cwd = Some(cwd);

        let ev_proxy = self.proxy.clone();
        let cb: SessionEventCallback = Arc::new(move |sid, event| match event {
            SessionEvent::Output(data) => {
                let _ = ev_proxy.send_event(AppEvent::PtyOutput(sid, data));
            }
            SessionEvent::Exited(code) => {
                let _ = ev_proxy.send_event(AppEvent::PtyExited(sid, code));
            }
            SessionEvent::Error(err) => {
                warn!(session = %sid, %err, "PTY error");
            }
        });

        if let Err(err) = self.pty.spawn(session_id, cfg, cb) {
            error!(shell = %shell.program, %err, "Failed to spawn shell");
            terminal.advance(format!("\r\n\x1b[31mFailed to spawn {}: {err}\x1b[0m\r\n", shell.program).as_bytes());
        }

        self.session_to_pane.insert(session_id, pane_id);
        self.panes.insert(
            pane_id,
            PaneRuntime {
                session_id,
                shell_id: shell.id,
                shell_name: shell.name,
                terminal,
                last_cols: cols,
                last_rows: rows,
                exited: false,
            },
        );
        pane_id
    }

    fn save_current_snapshot(&self) {
        let snap = WorkspaceSnapshot {
            version: 1,
            active_workspace: self.active_workspace,
            workspaces: self
                .workspaces
                .iter()
                .map(|ws| SingleWorkspaceSnapshot {
                    id: ws.id,
                    name: ws.name.clone(),
                    root_dir: ws.root_dir.clone(),
                    active_tab: ws.active_tab,
                    tabs: ws
                        .tabs
                        .iter()
                        .map(|tab| TabSnapshot {
                            id: tab.id,
                            title: tab.title.clone(),
                            root: SplitNodeSnapshot::from_tree(&tab.root, &|pid| {
                                if let Some(rt) = self.panes.get(&pid) {
                                    PaneSnapshot {
                                        id: pid,
                                        shell_id: rt.shell_id.clone(),
                                        cwd: rt.terminal.cwd(),
                                        title: rt.terminal.title(),
                                        scrollback_tail: rt.terminal.scrollback_lines(40),
                                    }
                                } else {
                                    PaneSnapshot {
                                        id: pid,
                                        shell_id: "cmd".into(),
                                        cwd: ws.root_dir.clone(),
                                        title: "closed".into(),
                                        scrollback_tail: Vec::new(),
                                    }
                                }
                            }),
                            active_pane: tab.active_pane,
                        })
                        .collect(),
                })
                .collect(),
        };
        if let Err(err) = save_snapshot(&self.config_manager.snapshot_path(), &snap) {
            warn!(%err, "Failed to save workspace snapshot");
        }
    }

    fn active_pane_id(&self) -> Option<PaneId> {
        self.workspaces
            .get(self.active_workspace)?
            .current_tab()
            .map(|t| t.active_pane)
    }

    fn new_tab(&mut self, shell_id: Option<String>) {
        let Some(ws) = self.workspaces.get(self.active_workspace) else {
            return;
        };
        let cwd = self
            .active_pane_id()
            .and_then(|pid| self.panes.get(&pid))
            .map(|rt| rt.terminal.cwd())
            .filter(|p| p.exists())
            .unwrap_or_else(|| ws.root_dir.clone());
        let shell = default_shell(
            &self.shells,
            shell_id
                .as_deref()
                .or(self.config.general.default_shell.as_deref()),
        );
        let pane_id = self.spawn_pane(shell.clone(), cwd, &[], 100, 30);
        let tab = Tab::new(shell.name, pane_id);
        if let Some(ws) = self.workspaces.get_mut(self.active_workspace) {
            ws.tabs.push(tab);
            ws.active_tab = ws.tabs.len() - 1;
        }
    }

    fn split_focused(&mut self, direction: SplitDirection) {
        let Some(target) = self.active_pane_id() else {
            return;
        };
        let cwd = self
            .panes
            .get(&target)
            .map(|rt| rt.terminal.cwd())
            .filter(|p| p.exists())
            .or_else(|| {
                self.workspaces
                    .get(self.active_workspace)
                    .map(|w| w.root_dir.clone())
            })
            .unwrap_or_else(|| PathBuf::from("."));
        let shell = default_shell(&self.shells, self.config.general.default_shell.as_deref());
        let new_pane = self.spawn_pane(shell, cwd, &[], 80, 24);
        if let Some(tab) = self
            .workspaces
            .get_mut(self.active_workspace)
            .and_then(|w| w.current_tab_mut())
        {
            tab.root.split_pane(target, direction, new_pane);
            tab.active_pane = new_pane;
        }
    }

    fn close_pane(&mut self, target: PaneId) {
        let mut tab_became_empty = false;
        if let Some(ws) = self.workspaces.get_mut(self.active_workspace) {
            if let Some(tab) = ws.current_tab_mut() {
                if let Some(next_focus) = tab.root.close_pane(target) {
                    tab.active_pane = next_focus;
                } else {
                    tab_became_empty = true;
                }
            }
        }
        self.kill_and_remove_pane(target);

        if tab_became_empty {
            let active_idx = self
                .workspaces
                .get(self.active_workspace)
                .map(|w| w.active_tab)
                .unwrap_or(0);
            self.close_tab(active_idx);
        }
    }

    fn close_tab(&mut self, idx: usize) {
        let (pane_ids, became_empty) = {
            let Some(ws) = self.workspaces.get_mut(self.active_workspace) else {
                return;
            };
            if idx >= ws.tabs.len() {
                return;
            }
            let tab = ws.tabs.remove(idx);
            let empty = ws.tabs.is_empty();
            if !empty {
                ws.active_tab = ws.active_tab.min(ws.tabs.len() - 1);
            }
            (tab.pane_ids(), empty)
        };
        for pid in pane_ids {
            self.kill_and_remove_pane(pid);
        }
        if became_empty {
            // Keep at least one tab open in the workspace.
            self.new_tab(None);
        }
    }

    fn kill_and_remove_pane(&mut self, pane_id: PaneId) {
        if let Some(rt) = self.panes.remove(&pane_id) {
            self.session_to_pane.remove(&rt.session_id);
            let _ = self.pty.kill(rt.session_id);
        }
    }

    fn handle_ui_actions(&mut self, actions: Vec<UiAction>, event_loop: &ActiveEventLoop) {
        for action in actions {
            match action {
                UiAction::ToggleSidebar => {
                    self.config.general.show_sidebar = !self.config.general.show_sidebar;
                }
                UiAction::SelectWorkspace(idx) => {
                    if idx < self.workspaces.len() {
                        self.active_workspace = idx;
                    }
                }
                UiAction::CreateWorkspace { name, root_dir } => {
                    let cwd = if root_dir.exists() {
                        root_dir
                    } else {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    };
                    let shell =
                        default_shell(&self.shells, self.config.general.default_shell.as_deref());
                    let pane = self.spawn_pane(shell.clone(), cwd.clone(), &[], 100, 30);
                    let tab = Tab::new(shell.name, pane);
                    self.workspaces.push(Workspace::new(name, cwd, tab));
                    self.active_workspace = self.workspaces.len() - 1;
                }
                UiAction::DeleteWorkspace(idx) => {
                    if self.workspaces.len() > 1 && idx < self.workspaces.len() {
                        let ws = self.workspaces.remove(idx);
                        for tab in ws.tabs {
                            for pid in tab.pane_ids() {
                                self.kill_and_remove_pane(pid);
                            }
                        }
                        self.active_workspace =
                            self.active_workspace.min(self.workspaces.len() - 1);
                    }
                }
                UiAction::SelectTab(idx) => {
                    if let Some(ws) = self.workspaces.get_mut(self.active_workspace) {
                        if idx < ws.tabs.len() {
                            ws.active_tab = idx;
                        }
                    }
                }
                UiAction::CloseTab(idx) => self.close_tab(idx),
                UiAction::NewTab(shell_id) => self.new_tab(shell_id),
                UiAction::SplitFocused(dir) => self.split_focused(dir),
                UiAction::CycleBackdrop => {
                    self.config.appearance.backdrop = self.config.appearance.backdrop.next();
                    if let Some(gpu) = &self.gpu {
                        apply_win11_backdrop(&gpu.window, self.config.appearance.backdrop);
                    }
                    self.ui_state.set_toast(format!(
                        "Backdrop: {}",
                        self.config.appearance.backdrop.label()
                    ));
                }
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
                    self.save_current_snapshot();
                    event_loop.exit();
                }
            }
        }
    }

    fn handle_shortcut(&mut self, key: &Key) -> bool {
        let ctrl = self.modifiers.control_key();
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();

        if ctrl && shift {
            if let Key::Character(c) = key {
                match c.to_ascii_lowercase().as_str() {
                    "t" => {
                        self.new_tab(None);
                        return true;
                    }
                    "w" => {
                        if let Some(pid) = self.active_pane_id() {
                            self.close_pane(pid);
                        }
                        return true;
                    }
                    "d" => {
                        self.split_focused(SplitDirection::Horizontal);
                        return true;
                    }
                    "e" => {
                        self.split_focused(SplitDirection::Vertical);
                        return true;
                    }
                    "c" => {
                        self.copy_selection();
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

        if alt && shift {
            if let Key::Character(c) = key {
                match c.to_ascii_lowercase().as_str() {
                    "d" => {
                        self.split_focused(SplitDirection::Horizontal);
                        return true;
                    }
                    "-" | "_" => {
                        self.split_focused(SplitDirection::Vertical);
                        return true;
                    }
                    _ => {}
                }
            }
        }

        if ctrl && !alt && !shift {
            if let Key::Character(c) = key {
                match c.to_ascii_lowercase().as_str() {
                    "b" => {
                        self.config.general.show_sidebar = !self.config.general.show_sidebar;
                        return true;
                    }
                    "=" | "+" => {
                        self.config.font.size = (self.config.font.size + 1.0).min(36.0);
                        return true;
                    }
                    "-" => {
                        self.config.font.size = (self.config.font.size - 1.0).max(8.0);
                        return true;
                    }
                    "0" => {
                        self.config.font.size = self.base_font_size;
                        return true;
                    }
                    _ => {}
                }
            }
            if matches!(key, Key::Named(NamedKey::Tab)) {
                self.cycle_tab(1);
                return true;
            }
        }

        if ctrl && shift && matches!(key, Key::Named(NamedKey::Tab)) {
            self.cycle_tab(-1);
            return true;
        }

        if alt && !ctrl && !shift {
            let dir = match key {
                Key::Named(NamedKey::ArrowLeft) => Some(NavDirection::Left),
                Key::Named(NamedKey::ArrowRight) => Some(NavDirection::Right),
                Key::Named(NamedKey::ArrowUp) => Some(NavDirection::Up),
                Key::Named(NamedKey::ArrowDown) => Some(NavDirection::Down),
                _ => None,
            };
            if let Some(d) = dir {
                self.focus_neighbor_pane(d);
                return true;
            }
        }

        false
    }

    fn cycle_tab(&mut self, delta: isize) {
        if let Some(ws) = self.workspaces.get_mut(self.active_workspace) {
            if ws.tabs.len() > 1 {
                let len = ws.tabs.len() as isize;
                ws.active_tab = ((ws.active_tab as isize + delta).rem_euclid(len)) as usize;
            }
        }
    }

    fn focus_neighbor_pane(&mut self, dir: NavDirection) {
        let Some(ws) = self.workspaces.get_mut(self.active_workspace) else {
            return;
        };
        let Some(tab) = ws.current_tab_mut() else {
            return;
        };
        let scale = self
            .gpu
            .as_ref()
            .map(|g| g.window.scale_factor() as f32)
            .unwrap_or(1.0);
        let div_px = self.config.appearance.divider_px * scale;
        if let Some(next) = tab
            .root
            .focus_direction(self.last_term_viewport_phys, div_px, tab.active_pane, dir)
        {
            tab.active_pane = next;
        }
    }

    fn copy_selection(&mut self) {
        let Some(pid) = self.active_pane_id() else {
            return;
        };
        let Some(rt) = self.panes.get(&pid) else {
            return;
        };
        if let Some(text) = rt.terminal.selected_text() {
            if let Some(cb) = &mut self.clipboard {
                let _ = cb.set_text(text);
                self.ui_state.set_toast("Copied selection");
            }
        }
    }

    fn paste_clipboard(&mut self) {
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
        let Some(rt) = self.panes.get(&pid) else {
            return;
        };
        let bytes = encode_paste(&text, rt.terminal.mode());
        let _ = self.pty.write(rt.session_id, &bytes);
    }

    fn pane_cell_at(&self, pane_id: PaneId, px: f32, py: f32) -> Option<(usize, usize)> {
        let rect = self
            .last_pane_rects
            .iter()
            .find(|(id, _)| *id == pane_id)?
            .1;
        let gpu = self.gpu.as_ref()?;
        let scale = gpu.window.scale_factor() as f32;
        let metrics = gpu.term_renderer.metrics();
        let pad_x = self.config.appearance.padding_x * scale;
        let pad_y = self.config.appearance.padding_y * scale;
        let col = ((px - rect.x - pad_x) / metrics.width).max(0.0) as usize;
        let row = ((py - rect.y - pad_y) / metrics.height).max(0.0) as usize;
        let rt = self.panes.get(&pane_id)?;
        Some((
            col.min(rt.last_cols.saturating_sub(1)),
            row.min(rt.last_rows.saturating_sub(1)),
        ))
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

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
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

        // Gather read-only metadata for egui chrome before borrowing gpu mutably.
        let active_pane = self.active_pane_id();
        let (active_shell_name, active_cwd_str, active_dims) = active_pane
            .and_then(|pid| self.panes.get(&pid))
            .map(|rt| {
                (
                    rt.shell_name.clone(),
                    rt.terminal.cwd().to_string_lossy().to_string(),
                    (rt.last_cols, rt.last_rows),
                )
            })
            .unwrap_or_else(|| ("Shell".into(), String::new(), (80, 24)));
        let config_path_str = self.config_manager.config_path.to_string_lossy().to_string();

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
                    show_sidebar: self.config.general.show_sidebar,
                    sidebar_width: self.config.general.sidebar_width,
                    backdrop: self.config.appearance.backdrop,
                    maximized,
                    active_shell_name: &active_shell_name,
                    active_cwd: &active_cwd_str,
                    active_dims,
                    config_path: &config_path_str,
                },
            ));
        });
        let ui_out = ui_out.expect("egui frame output produced");
        gpu.egui_state
            .handle_platform_output(&gpu.window, full_output.platform_output);

        let term_vp_phys = Rect::new(
            ui_out.terminal_viewport_logical.x * scale,
            ui_out.terminal_viewport_logical.y * scale,
            ui_out.terminal_viewport_logical.width * scale,
            ui_out.terminal_viewport_logical.height * scale,
        );
        self.last_term_viewport_phys = term_vp_phys;

        // Compute pane rects and resize ConPTY sessions only when (cols, rows) changed.
        let div_px = (self.config.appearance.divider_px * scale).max(2.0);
        let (pane_rects, dividers) = self
            .workspaces
            .get(self.active_workspace)
            .and_then(|w| w.current_tab())
            .map(|t| t.root.compute_layout(term_vp_phys, div_px))
            .unwrap_or_default();
        self.last_pane_rects = pane_rects.clone();
        self.last_dividers = dividers;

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
                    let _ = self.pty.resize(rt.session_id, cols as u16, rows as u16);
                }
            }
        }

        // Snapshot all visible panes cleanly
        let snapshots: Vec<(PaneId, Rect, aeterm_core::RenderSnapshot)> = pane_rects
            .iter()
            .filter_map(|(pid, rect)| {
                let rt = self.panes.get(pid)?;
                Some((*pid, *rect, rt.terminal.snapshot(&self.config.appearance.theme)))
            })
            .collect();

        // Anchor OS IME popup to focused pane cursor when egui isn't capturing text input.
        if !ui_out.egui_wants_keyboard {
            if let Some((_, rect, snap)) = snapshots
                .iter()
                .find(|(pid, _, _)| Some(*pid) == active_pane)
            {
                TerminalImeState::sync_cursor_area(
                    &gpu.window,
                    *rect,
                    pad_x,
                    pad_y,
                    snap.cursor,
                    metrics,
                );
            }
        }

        let preedit = if ui_out.egui_wants_keyboard {
            None
        } else {
            self.ime.active_preedit()
        };

        let render_inputs: Vec<PaneRenderInput<'_>> = snapshots
            .iter()
            .map(|(pid, rect, snap)| PaneRenderInput {
                rect: *rect,
                snapshot: snap,
                focused: Some(*pid) == active_pane,
                padding_x: pad_x,
                padding_y: pad_y,
                preedit: if Some(*pid) == active_pane {
                    preedit
                } else {
                    None
                },
            })
            .collect();

        gpu.term_renderer.prepare(
            &gpu.device,
            &gpu.queue,
            surface_size,
            &self.config.appearance.theme,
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

        gpu.egui_renderer
            .update_buffers(&gpu.device, &gpu.queue, &mut encoder, &paint_jobs, &screen_desc);

        let bg_rgb = self.config.appearance.theme.background_rgb();
        let clear_alpha = if matches!(self.config.appearance.backdrop, aeterm_core::BackdropMode::None) {
            1.0
        } else {
            self.config.appearance.background_opacity.clamp(0.0, 0.92) as f64
        };
        let clear_color = wgpu::Color {
            r: bg_rgb[0] as f64 / 255.0 * clear_alpha,
            g: bg_rgb[1] as f64 / 255.0 * clear_alpha,
            b: bg_rgb[2] as f64 / 255.0 * clear_alpha,
            a: clear_alpha,
        };

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aeterm-term-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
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
            gpu.term_renderer.render(&mut rpass);
        }

        {
            let mut rpass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("aeterm-egui-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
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
            gpu.egui_renderer
                .render(&mut rpass, &paint_jobs, &screen_desc);
        }

        for id in &textures_to_free {
            gpu.egui_renderer.free_texture(id);
        }

        gpu.queue.submit(std::iter::once(encoder.finish()));
        gpu.queue.present(frame);

        // Execute UI actions after dropping render borrow.
        self.handle_ui_actions(ui_out.actions, event_loop);

        if self.smoke_test {
            self.smoke_frames += 1;
            if self.smoke_frames >= 3 {
                self.save_current_snapshot();
                println!(
                    "AETERM_SMOKE_TEST_OK frames={} shells={} workspaces={} panes={}",
                    self.smoke_frames,
                    self.shells.len(),
                    self.workspaces.len(),
                    self.panes.len()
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
        let attrs = WindowAttributes::default()
            .with_title("aeterm")
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size(LogicalSize::new(1280.0, 780.0))
            .with_min_inner_size(LogicalSize::new(560.0, 360.0));
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("create main winit window"),
        );
        window.set_ime_allowed(true);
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

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::PtyOutput(sid, data) => {
                if let Some(pid) = self.session_to_pane.get(&sid) {
                    if let Some(rt) = self.panes.get(pid) {
                        rt.terminal.advance(&data);
                    }
                }
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            }
            AppEvent::PtyExited(sid, code) => {
                if let Some(pid) = self.session_to_pane.get(&sid) {
                    if let Some(rt) = self.panes.get_mut(pid) {
                        rt.exited = true;
                        let msg = format!(
                            "\r\n\x1b[2m[process exited with code {:?}]\x1b[0m\r\n",
                            code.unwrap_or(0)
                        );
                        rt.terminal.advance(msg.as_bytes());
                    }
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
                self.base_font_size = new_cfg.font.size;
                self.config = new_cfg;
                if backdrop_changed {
                    if let Some(g) = &self.gpu {
                        apply_win11_backdrop(&g.window, self.config.appearance.backdrop);
                    }
                }
                self.ui_state.set_toast("Config reloaded");
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if matches!(event, WindowEvent::ModifiersChanged(m) if { self.modifiers = m.state(); false })
        {
            return;
        }
        if let WindowEvent::ModifiersChanged(m) = &event {
            self.modifiers = m.state();
        }

        // Intercept global shortcuts before egui consumes them.
        if let WindowEvent::KeyboardInput {
            event: ref key_ev, ..
        } = event
        {
            if key_ev.state == ElementState::Pressed && self.handle_shortcut(&key_ev.logical_key) {
                if let Some(g) = &self.gpu {
                    g.window.request_redraw();
                }
                return;
            }
        }

        let (egui_consumed, egui_wants_kb) = if let Some(gpu) = self.gpu.as_mut() {
            let resp = gpu.egui_state.on_window_event(&gpu.window, &event);
            if resp.repaint {
                gpu.window.request_redraw();
            }
            (resp.consumed, gpu.egui_ctx.egui_wants_keyboard_input())
        } else {
            (false, false)
        };

        match event {
            WindowEvent::CloseRequested => {
                self.save_current_snapshot();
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
                            self.ime.set_preedit(text, cursor);
                        }
                        Ime::Commit(text) => {
                            self.ime.clear();
                            if !text.is_empty() {
                                if let Some(pid) = self.active_pane_id() {
                                    if let Some(rt) = self.panes.get(&pid) {
                                        let _ = self.pty.write(rt.session_id, text.as_bytes());
                                    }
                                }
                            }
                        }
                        Ime::Disabled => self.ime.clear(),
                        Ime::Enabled => {}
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

                if let Some(drag) = self.dragging_divider.clone() {
                    let ratio = match drag.direction {
                        SplitDirection::Horizontal => {
                            (px - drag.container.x) / drag.container.width.max(1.0)
                        }
                        SplitDirection::Vertical => {
                            (py - drag.container.y) / drag.container.height.max(1.0)
                        }
                    };
                    if let Some(tab) = self
                        .workspaces
                        .get_mut(self.active_workspace)
                        .and_then(|w| w.current_tab_mut())
                    {
                        tab.root.set_split_ratio(&drag.path, ratio);
                    }
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                    return;
                }

                if let Some(pid) = self.selecting_pane {
                    if let Some((col, row)) = self.pane_cell_at(pid, px, py) {
                        if let Some(rt) = self.panes.get(&pid) {
                            rt.terminal.update_selection(col, row);
                        }
                        if let Some(g) = &self.gpu {
                            g.window.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (px, py) = self.cursor_pos_phys;
                if button == MouseButton::Left && state == ElementState::Pressed {
                    if let Some(dir) = self.borderless_resize_direction(px, py) {
                        if let Some(gpu) = &self.gpu {
                            let _ = gpu.window.drag_resize_window(dir);
                        }
                        return;
                    }
                }
                if state == ElementState::Released {
                    self.dragging_divider = None;
                    self.selecting_pane = None;
                    return;
                }
                if egui_consumed {
                    return;
                }

                if button == MouseButton::Left {
                    // Check split divider hit first
                    if let Some(hit) = self
                        .last_dividers
                        .iter()
                        .find(|d| d.rect.inflate_hit(4.0).contains(px, py))
                    {
                        self.dragging_divider = Some(ActiveDividerDrag {
                            direction: hit.direction,
                            path: hit.path.clone(),
                            container: hit.container,
                        });
                        return;
                    }

                    // Focus clicked pane & start text selection
                    if let Some((pid, _)) = self
                        .last_pane_rects
                        .iter()
                        .find(|(_, r)| r.contains(px, py))
                        .copied()
                    {
                        if let Some(tab) = self
                            .workspaces
                            .get_mut(self.active_workspace)
                            .and_then(|w| w.current_tab_mut())
                        {
                            tab.active_pane = pid;
                        }
                        if let Some((col, row)) = self.pane_cell_at(pid, px, py) {
                            if let Some(rt) = self.panes.get(&pid) {
                                let mode = rt.terminal.mode();
                                if mode.intersects(TermMode::MOUSE_REPORT_CLICK | TermMode::MOUSE_MOTION | TermMode::MOUSE_DRAG) {
                                    let bytes = encode_mouse_sgr(0, col, row, true);
                                    let _ = self.pty.write(rt.session_id, &bytes);
                                } else {
                                    rt.terminal.start_selection(col, row, SelectionType::Simple);
                                    self.selecting_pane = Some(pid);
                                }
                            }
                        }
                        if let Some(g) = &self.gpu {
                            g.window.request_redraw();
                        }
                    }
                } else if button == MouseButton::Right {
                    if let Some(pid) = self.active_pane_id() {
                        let has_sel = self
                            .panes
                            .get(&pid)
                            .is_some_and(|rt| rt.terminal.has_selection());
                        if has_sel {
                            self.copy_selection();
                            if let Some(rt) = self.panes.get(&pid) {
                                rt.terminal.clear_selection();
                            }
                        } else {
                            self.paste_clipboard();
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if egui_consumed || !self.last_term_viewport_phys.contains(self.cursor_pos_phys.0, self.cursor_pos_phys.1) {
                    return;
                }
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as i32 * 3,
                    MouseScrollDelta::PixelDelta(p) => (p.y / 24.0).round() as i32,
                };
                if lines != 0 {
                    if let Some(pid) = self.active_pane_id() {
                        if let Some(rt) = self.panes.get(&pid) {
                            let mode = rt.terminal.mode();
                            if mode.contains(TermMode::MOUSE_REPORT_CLICK) {
                                let btn = if lines > 0 { 64 } else { 65 };
                                let bytes = encode_mouse_sgr(btn, 0, 0, true);
                                let _ = self.pty.write(rt.session_id, &bytes);
                            } else {
                                rt.terminal.scroll_display(lines);
                            }
                        }
                    }
                    if let Some(g) = &self.gpu {
                        g.window.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event: key_ev, .. } => {
                if egui_wants_kb || key_ev.state != ElementState::Pressed {
                    return;
                }
                // Let IME commit deliver composition text without double-typing.
                if self.ime.active_preedit().is_some() {
                    return;
                }
                let Some(pid) = self.active_pane_id() else {
                    return;
                };
                let Some(rt) = self.panes.get(&pid) else {
                    return;
                };
                let mods = Modifiers {
                    ctrl: self.modifiers.control_key(),
                    alt: self.modifiers.alt_key(),
                    shift: self.modifiers.shift_key(),
                };
                let key_input = map_winit_key(&key_ev.logical_key, mods);
                if let Some(input) = key_input {
                    if let Some(bytes) = encode_key(input, mods, rt.terminal.mode()) {
                        rt.terminal.clear_selection();
                        rt.terminal.scroll_to_bottom();
                        let _ = self.pty.write(rt.session_id, &bytes);
                    }
                }
            }
            _ => {}
        }
    }
}

trait RectExt {
    fn inflate_hit(&self, pad: f32) -> Rect;
}

impl RectExt for Rect {
    fn inflate_hit(&self, pad: f32) -> Rect {
        Rect::new(
            self.x - pad,
            self.y - pad,
            self.width + pad * 2.0,
            self.height + pad * 2.0,
        )
    }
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

fn init_gpu(window: Arc<Window>, config: &AppConfig) -> Result<GpuState> {
    let try_backend = |backends: wgpu::Backends| -> Result<(wgpu::Surface<'static>, wgpu::Adapter)> {
        let mut desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(Arc::clone(&window)));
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

    // Prefer DX12 on Windows 11 so swapchains expose PreMultiplied alpha for real Mica/Acrylic.
    let (surface, adapter) = try_backend(wgpu::Backends::DX12)
        .or_else(|err| {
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

    let egui_ctx = egui::Context::default();
    configure_egui_fonts(&egui_ctx);
    apply_egui_theme(&egui_ctx);
    let egui_state = EguiWinitState::new(
        egui_ctx.clone(),
        egui::ViewportId::ROOT,
        &window,
        Some(scale),
        None,
        None,
    );
    let egui_renderer = EguiRenderer::new(&device, format, RendererOptions::default());

    info!(?format, ?alpha_mode, scale, "Initialized GPU pipeline");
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
    })
}

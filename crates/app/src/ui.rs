use crate::i18n;
use crate::icons;
use aeterm_agent_watch::AgentState;
use aeterm_core::{
    sanitize_dir_path, BackdropMode, CursorStyleConfig, HookInstallStatus, LanguageConfig,
    LaunchTabSpec, Rect, ShellKind, ShellProfile, TabId, ThemeConfig, UiLocale, Workspace,
    WorkspaceProfile,
};
use egui::{
    Align, Color32, Context, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily,
    Frame, Id, Key, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2,
};
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const TOP_BAR_HEIGHT: f32 = 40.0;
const CAPTION_BTN_WIDTH: f32 = 44.0;
const PILL_HEIGHT: f32 = 28.0;
const SIDEBAR_MIN_W: f32 = 180.0;
const SIDEBAR_MAX_W: f32 = 360.0;
const SIDEBAR_FOOTER_HEIGHT: f32 = 40.0;

#[derive(Debug, Clone)]
pub struct TabDisplayMeta {
    pub display_title: String,
    pub subtitle: String,
    pub shell_kind: ShellKind,
    pub is_agent: bool,
    pub agent_state: AgentState,
    pub unread_attention: bool,
    pub exited: bool,
    pub can_rename: bool,
    pub has_custom_title: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCmd {
    NewWorkspace,
    EditCurrentWorkspace,
    LaunchWorkspaceTemplate,
    SaveWorkspaceTemplate,
    CloseAllTabsInWorkspace,
    NewTab,
    DuplicateTab,
    CloseTab,
    Find,
    ToggleSidebar,
    OpenSettings,
    CycleBackdrop,
    ClearTerminal,
    CopySelection,
    PasteClipboard,
    JumpToBottom,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ApplyThemeObsidian,
    ApplyThemeCharcoal,
    ApplyThemeCampbell,
    ApplyThemeOneHalf,
    ApplyThemeLight,
    SetLanguageAuto,
    SetLanguageZhCn,
    SetLanguageEnUs,
}

#[derive(Debug, Clone)]
pub enum UiAction {
    ToggleSidebar,
    ResizeSidebar(f32),
    SaveSidebarWidth,
    SelectWorkspace(usize),
    ToggleWorkspaceCollapsed(usize),
    SelectWorkspaceTab {
        ws_idx: usize,
        tab_idx: usize,
    },
    NewTabInWorkspace {
        ws_idx: usize,
        shell_id: Option<String>,
    },
    CloseTabInWorkspace {
        ws_idx: usize,
        tab_idx: usize,
    },
    DuplicateTabInWorkspace {
        ws_idx: usize,
        tab_idx: usize,
    },
    CloseOtherTabsInWorkspace {
        ws_idx: usize,
        keep_idx: usize,
    },
    CloseTabsToRightInWorkspace {
        ws_idx: usize,
        idx: usize,
    },
    MoveTabInWorkspace {
        ws_idx: usize,
        from: usize,
        to: usize,
    },
    RenameTabInWorkspace {
        ws_idx: usize,
        tab_idx: usize,
        title: Option<String>,
    },
    InstallAgyHook,
    UninstallAgyHook,
    InstallCodexHook,
    UninstallCodexHook,
    BrowseWorkspaceDir,
    BrowseEditWorkspaceDir,
    CreateWorkspace {
        name: String,
        root_dir: PathBuf,
        create_dir_if_missing: bool,
        start_dormant: bool,
    },
    OpenEditWorkspace(usize),
    CaptureTemplateIntoEditor(usize),
    UpdateWorkspaceSettings {
        idx: usize,
        name: String,
        root_dir: PathBuf,
        create_dir_if_missing: bool,
        profile: WorkspaceProfile,
        launch_template: Vec<LaunchTabSpec>,
    },
    LaunchWorkspaceTemplate(usize),
    SaveWorkspaceTemplateFromCurrent(usize),
    CloseAllTabsInWorkspace(usize),
    MoveWorkspace {
        from: usize,
        to: usize,
    },
    RenameWorkspace {
        idx: usize,
        name: String,
    },
    DeleteWorkspace(usize),
    OpenInExplorer(PathBuf),
    SelectTab(usize),
    CloseTab(usize),
    MoveTab {
        from: usize,
        to: usize,
    },
    NewTab(Option<String>),
    CommitTabSwitcher(TabId),
    CycleBackdrop,
    OpenFind,
    SearchQueryChanged {
        query: String,
        case_sensitive: bool,
    },
    SearchNext,
    SearchPrev,
    CloseFind,
    OpenPalette,
    ClosePalette,
    ExecutePalette(PaletteCmd),
    ToggleSettings,
    ApplyTheme(String),
    UpdateFontFamily(String),
    UpdateFontSize(f32),
    UpdateLineHeight(f32),
    UpdateBackgroundOpacity(f32),
    UpdatePadding {
        x: f32,
        y: f32,
    },
    SetCursorStyle(CursorStyleConfig),
    ToggleCursorBlink,
    ToggleCopyOnSelect,
    ToggleRestoreSnapshot,
    SetLanguage(LanguageConfig),
    SaveConfig,
    ClearTerminal,
    CopySelection,
    PasteClipboard,
    CopyCwd,
    JumpToBottom,
    ZoomReset,
    WindowDrag,
    WindowToggleMaximize,
    WindowMinimize,
    WindowClose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Appearance,
    Typography,
    Behavior,
}

#[derive(Clone, Copy)]
pub struct FluentPalette {
    pub is_light: bool,
    pub sidebar_bg: Color32,
    pub topbar_bg: Color32,
    pub surface_card: Color32,
    pub surface_card_hover: Color32,
    pub surface_elevated: Color32,
    pub overlay_bg: Color32,
    pub input_bg: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    pub scrim: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub close_hover_red: Color32,
    pub keycap_bg: Color32,
    pub keycap_border: Color32,
    pub toast_fg: Color32,
    pub toast_err: Color32,
}

impl FluentPalette {
    pub fn from_theme(theme: &ThemeConfig) -> Self {
        let [br, bg, bb] = theme.background_rgb();
        let is_light = theme.is_light();

        if is_light {
            let accent = Color32::from_rgb(0, 95, 184);
            Self {
                is_light: true,
                sidebar_bg: Color32::from_rgb(241, 243, 247),
                topbar_bg: Color32::from_rgb(246, 247, 250),
                surface_card: Color32::from_rgba_unmultiplied(15, 20, 35, 10),
                surface_card_hover: Color32::from_rgba_unmultiplied(15, 20, 35, 18),
                surface_elevated: Color32::from_rgb(255, 255, 255),
                overlay_bg: Color32::from_rgb(252, 252, 254),
                input_bg: Color32::from_rgb(242, 244, 248),
                border_subtle: Color32::from_rgba_unmultiplied(15, 20, 35, 22),
                border_strong: Color32::from_rgba_unmultiplied(15, 20, 35, 42),
                scrim: Color32::from_rgba_unmultiplied(10, 12, 18, 90),
                text_primary: Color32::from_rgb(22, 24, 30),
                text_secondary: Color32::from_rgb(66, 70, 84),
                text_muted: Color32::from_rgb(112, 118, 134),
                accent,
                accent_soft: accent.linear_multiply(0.14),
                close_hover_red: Color32::from_rgb(212, 54, 42),
                keycap_bg: Color32::from_rgba_unmultiplied(15, 20, 35, 12),
                keycap_border: Color32::from_rgba_unmultiplied(15, 20, 35, 26),
                toast_fg: Color32::from_rgb(22, 140, 74),
                toast_err: Color32::from_rgb(208, 56, 56),
            }
        } else {
            let accent = if theme.name.eq_ignore_ascii_case("obsidian") {
                Color32::from_rgb(110, 123, 242)
            } else if theme.name.eq_ignore_ascii_case("one half dark") {
                Color32::from_rgb(97, 175, 239)
            } else {
                Color32::from_rgb(84, 140, 255)
            };
            let sidebar_bg = if theme.name.eq_ignore_ascii_case("obsidian") {
                Color32::from_rgb(12, 13, 17)
            } else {
                Color32::from_rgb(
                    br.saturating_sub(6).max(10),
                    bg.saturating_sub(6).max(10),
                    bb.saturating_sub(5).max(12),
                )
            };
            let topbar_bg = if theme.name.eq_ignore_ascii_case("obsidian") {
                Color32::from_rgb(15, 16, 21)
            } else {
                Color32::from_rgb(
                    br.saturating_sub(4).max(12),
                    bg.saturating_sub(4).max(12),
                    bb.saturating_sub(3).max(14),
                )
            };
            let overlay_bg = if theme.name.eq_ignore_ascii_case("obsidian") {
                Color32::from_rgb(22, 24, 32)
            } else {
                Color32::from_rgb(
                    br.saturating_add(12).min(40),
                    bg.saturating_add(12).min(42),
                    bb.saturating_add(16).min(48),
                )
            };
            Self {
                is_light: false,
                sidebar_bg,
                topbar_bg,
                surface_card: Color32::from_rgba_unmultiplied(255, 255, 255, 9),
                surface_card_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 15),
                surface_elevated: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                overlay_bg,
                input_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 68),
                border_subtle: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                border_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                scrim: Color32::from_rgba_unmultiplied(6, 7, 11, 145),
                text_primary: Color32::from_rgb(236, 238, 245),
                text_secondary: Color32::from_rgb(184, 189, 204),
                text_muted: Color32::from_rgb(122, 128, 146),
                accent,
                accent_soft: Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36),
                close_hover_red: Color32::from_rgb(214, 58, 48),
                keycap_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 14),
                keycap_border: Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                toast_fg: Color32::from_rgb(126, 214, 165),
                toast_err: Color32::from_rgb(240, 113, 120),
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct TabSwitcherState {
    pub order: Vec<TabId>,
    pub selected: usize,
}

#[derive(Debug, Clone)]
pub struct RenameTabState {
    pub ws_idx: usize,
    pub tab_idx: usize,
    pub buf: String,
    pub in_sidebar: bool,
    pub focus_pending: bool,
}

#[derive(Debug, Clone)]
pub struct RenameWsState {
    pub ws_idx: usize,
    pub buf: String,
    pub focus_pending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InlineRenameResult {
    Editing,
    Commit,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct LaunchTabDraft {
    pub title: String,
    pub shell_id: Option<String>,
    pub cwd: String,
    pub command: String,
}

impl LaunchTabDraft {
    pub fn from_spec(spec: &LaunchTabSpec) -> Self {
        Self {
            title: spec.title.clone().unwrap_or_default(),
            shell_id: spec.shell_id.clone(),
            cwd: spec
                .cwd
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
            command: spec.command.clone().unwrap_or_default(),
        }
    }

    pub fn to_spec(&self) -> LaunchTabSpec {
        let title = {
            let t = self.title.trim();
            (!t.is_empty()).then(|| t.to_string())
        };
        let cwd = {
            let c = self.cwd.trim();
            (!c.is_empty()).then(|| PathBuf::from(c))
        };
        let command = {
            let cmd = self.command.trim();
            (!cmd.is_empty()).then(|| cmd.to_string())
        };
        LaunchTabSpec {
            title,
            shell_id: self.shell_id.clone(),
            cwd,
            command,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EditWorkspaceState {
    pub ws_idx: usize,
    pub name: String,
    pub root_dir: String,
    pub default_shell: Option<String>,
    pub env_rows: Vec<(String, String)>,
    pub init_command: String,
    pub template_rows: Vec<LaunchTabDraft>,
    pub error: Option<String>,
    pub focus_pending: bool,
}

#[derive(Default)]
pub struct UiState {
    pub show_new_workspace: bool,
    pub new_ws_focus_pending: bool,
    pub new_ws_name: String,
    pub new_ws_name_edited: bool,
    pub new_ws_dir: String,
    pub new_ws_start_dormant: bool,
    pub new_ws_error: Option<String>,
    pub editing_workspace: Option<EditWorkspaceState>,
    pub renaming_tab: Option<RenameTabState>,
    pub renaming_ws: Option<RenameWsState>,
    pub tab_switcher: Option<TabSwitcherState>,
    pub dragging_tab: Option<usize>,
    pub dragging_sidebar_tab: Option<(usize, usize)>,
    pub dragging_workspace: Option<usize>,
    pub resizing_sidebar: bool,
    pub show_find: bool,
    pub find_focus_pending: bool,
    pub find_query: String,
    pub find_case_sensitive: bool,
    pub find_match_count: usize,
    pub find_active_idx: Option<usize>,
    pub show_palette: bool,
    pub palette_focus_pending: bool,
    pub palette_query: String,
    pub palette_selected: usize,
    pub show_settings: bool,
    pub settings_tab: SettingsTab,
    pub status_toast: Option<(String, Instant)>,
    pub status_toast_is_error: bool,
    pub zoom_hud: Option<(f32, f32, Instant)>,
    pub resize_hud: Option<(usize, usize, Instant)>,
    pub last_theme_key: String,
    pub context_menu_pos: Option<egui::Pos2>,
}

impl UiState {
    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
        self.status_toast_is_error = false;
    }

    pub fn set_error_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
        self.status_toast_is_error = true;
    }

    pub fn show_zoom_hud(&mut self, font_size: f32, base_size: f32) {
        self.zoom_hud = Some((font_size, base_size, Instant::now()));
    }

    pub fn show_resize_hud(&mut self, cols: usize, rows: usize) {
        self.resize_hud = Some((cols, rows, Instant::now()));
    }

    pub fn any_modal_open(&self) -> bool {
        self.show_palette
            || self.show_new_workspace
            || self.editing_workspace.is_some()
            || self.show_settings
            || self.renaming_tab.is_some()
            || self.renaming_ws.is_some()
    }
}

pub struct UiFrameInput<'a> {
    pub workspaces: &'a [Workspace],
    pub active_workspace: usize,
    pub shells: &'a [ShellProfile],
    pub available_mono_fonts: &'a [String],
    pub show_sidebar: bool,
    pub sidebar_width: f32,
    pub backdrop: BackdropMode,
    pub background_opacity: f32,
    pub restore_snapshot: bool,
    pub maximized: bool,
    pub active_shell_kind: ShellKind,
    /// Per-workspace, per-tab presentation metadata computed by `app.rs`.
    pub workspace_tabs_meta: &'a [Vec<TabDisplayMeta>],
    /// Parallel to `workspaces`: number of unhydrated snapshot tabs awaiting lazy restore.
    pub pending_workspace_tabs: &'a [usize],
    pub active_cwd: &'a str,
    pub active_display_offset: usize,
    pub config_path: &'a str,
    pub theme: &'a ThemeConfig,
    pub font_family: &'a str,
    pub font_size: f32,
    pub base_font_size: f32,
    pub line_height: f32,
    pub padding_x: f32,
    pub padding_y: f32,
    pub cursor_style: CursorStyleConfig,
    pub cursor_blink: bool,
    pub has_selection: bool,
    pub copy_on_select: bool,
    pub agy_hook_status: HookInstallStatus,
    pub codex_hook_status: HookInstallStatus,
    pub language: LanguageConfig,
    pub locale: UiLocale,
}

pub struct UiFrameOutput {
    pub actions: Vec<UiAction>,
    pub terminal_viewport_logical: Rect,
    pub egui_wants_keyboard: bool,
    pub egui_wants_pointer: bool,
}

/// Loads Windows 11 native `Segoe UI` first, then `Microsoft YaHei UI` (CJK) and `Segoe UI Symbol`.
pub fn configure_egui_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut prop_chain = Vec::new();
    let mut mono_chain = Vec::new();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("win_segoe".to_owned(), Arc::new(FontData::from_owned(bytes)));
        prop_chain.push("win_segoe".to_owned());
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert("win_consolas".to_owned(), Arc::new(FontData::from_owned(bytes)));
        mono_chain.push("win_consolas".to_owned());
    }
    for path in [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_cjk".to_owned(), Arc::new(FontData::from_owned(bytes)));
            prop_chain.push("win_cjk".to_owned());
            mono_chain.push("win_cjk".to_owned());
            break;
        }
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
        fonts
            .font_data
            .insert("win_sym".to_owned(), Arc::new(FontData::from_owned(bytes)));
        prop_chain.push("win_sym".to_owned());
        mono_chain.push("win_sym".to_owned());
    }

    let prop_entry = fonts.families.entry(FontFamily::Proportional).or_default();
    for name in prop_chain.into_iter().rev() {
        prop_entry.insert(0, name);
    }
    let mono_entry = fonts.families.entry(FontFamily::Monospace).or_default();
    for name in mono_chain.into_iter().rev() {
        mono_entry.insert(0, name);
    }

    ctx.set_fonts(fonts);
}

pub fn apply_egui_theme(ctx: &Context, theme: &ThemeConfig) {
    let p = FluentPalette::from_theme(theme);
    let mut visuals = if p.is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.window_fill = p.overlay_bg;
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.extreme_bg_color = p.input_bg;
    visuals.window_stroke = Stroke::new(1.0, p.border_strong);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.inactive.bg_fill = p.surface_card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);
    visuals.widgets.hovered.bg_fill = p.surface_card_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border_strong);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);
    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);
    visuals.override_text_color = Some(p.text_primary);
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if p.is_light { 36 } else { 150 }),
    };
    ctx.set_visuals(visuals);
}

fn shell_accent(kind: ShellKind, p: &FluentPalette) -> Color32 {
    if p.is_light {
        match kind {
            ShellKind::Pwsh | ShellKind::WindowsPowerShell => Color32::from_rgb(0, 95, 184),
            ShellKind::Cmd => Color32::from_rgb(90, 96, 112),
            ShellKind::GitBash => Color32::from_rgb(208, 86, 44),
            ShellKind::Wsl => Color32::from_rgb(186, 128, 22),
            ShellKind::Custom => Color32::from_rgb(46, 146, 86),
        }
    } else {
        match kind {
            ShellKind::Pwsh => Color32::from_rgb(112, 168, 255),
            ShellKind::WindowsPowerShell => Color32::from_rgb(120, 152, 224),
            ShellKind::Cmd => Color32::from_rgb(168, 174, 190),
            ShellKind::GitBash => Color32::from_rgb(240, 128, 92),
            ShellKind::Wsl => Color32::from_rgb(236, 186, 88),
            ShellKind::Custom => Color32::from_rgb(126, 214, 165),
        }
    }
}

pub fn draw_chrome(
    ui: &mut Ui,
    state: &mut UiState,
    input: UiFrameInput<'_>,
) -> UiFrameOutput {
    let ctx = ui.ctx().clone();
    let p = FluentPalette::from_theme(input.theme);

    let theme_key = format!("{}:{}", input.theme.name, input.theme.background);
    if state.last_theme_key != theme_key {
        apply_egui_theme(&ctx, input.theme);
        state.last_theme_key = theme_key;
    }

    let mut actions = Vec::new();
    let tr = i18n::strings(input.locale);
    let mut sidebar_rect_opt: Option<egui::Rect> = None;

    // ─── 1. Full-Height Resizable Left Sidebar (Arc / Cursor Layout) ─────────
    if input.show_sidebar {
        let sb_width = input.sidebar_width.clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
        let sb_resp = egui::Panel::left("aeterm_sidebar")
            .exact_size(sb_width)
            .frame(Frame::NONE.fill(p.sidebar_bg).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                let full_sb = ui.max_rect();
                // Right hairline separator
                ui.painter().line_segment(
                    [
                        egui::pos2(full_sb.max.x - 0.5, full_sb.min.y),
                        egui::pos2(full_sb.max.x - 0.5, full_sb.max.y),
                    ],
                    Stroke::new(1.0, p.border_subtle),
                );

                // Sidebar Header (40px — aligned with right topbar)
                let (hdr_rect, _) =
                    ui.allocate_exact_size(Vec2::new(full_sb.width(), TOP_BAR_HEIGHT), Sense::hover());
                ui.painter().line_segment(
                    [
                        egui::pos2(hdr_rect.min.x, hdr_rect.max.y - 0.5),
                        egui::pos2(hdr_rect.max.x, hdr_rect.max.y - 0.5),
                    ],
                    Stroke::new(1.0, p.border_subtle),
                );

                let hdr_hover = ctx.pointer_hover_pos();
                // Logo + brand
                icons::draw_app_logo(
                    ui.painter(),
                    egui::pos2(hdr_rect.min.x + 21.0, hdr_rect.center().y),
                    p.accent,
                );
                ui.painter().text(
                    egui::pos2(hdr_rect.min.x + 36.0, hdr_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "aeterm",
                    egui::FontId::proportional(13.5),
                    p.text_primary,
                );

                // Collapse sidebar button (right-aligned) — New Workspace moved to single-row footer
                let collapse_rect = egui::Rect::from_center_size(
                    egui::pos2(hdr_rect.max.x - 20.0, hdr_rect.center().y),
                    Vec2::splat(26.0),
                );
                let drag_rect = egui::Rect::from_min_max(
                    egui::pos2(hdr_rect.min.x + 86.0, hdr_rect.min.y),
                    egui::pos2(collapse_rect.min.x - 4.0, hdr_rect.max.y),
                );
                let drag_resp = ui.interact(
                    drag_rect,
                    Id::unique("sidebar_hdr_drag"),
                    Sense::click_and_drag(),
                );
                if drag_resp.double_clicked() {
                    actions.push(UiAction::WindowToggleMaximize);
                } else if drag_resp.drag_started() {
                    actions.push(UiAction::WindowDrag);
                }

                let col_hov = hdr_hover.is_some_and(|pt| collapse_rect.contains(pt));
                let col_resp = ui.interact(
                    collapse_rect,
                    Id::unique("sidebar_collapse_btn"),
                    Sense::click(),
                );
                if col_hov {
                    ui.painter()
                        .rect_filled(collapse_rect, CornerRadius::same(6), p.surface_card_hover);
                }
                icons::draw_sidebar_toggle(
                    ui.painter(),
                    collapse_rect.center(),
                    if col_hov { p.text_primary } else { p.text_muted },
                    true,
                );
                if col_resp
                    .on_hover_text(tr.sidebar_collapse_tooltip)
                    .clicked()
                {
                    actions.push(UiAction::ToggleSidebar);
                }

                // Body + sleek single-row Footer
                let body_h = (ui.available_height() - SIDEBAR_FOOTER_HEIGHT).max(60.0);

                ui.allocate_ui_with_layout(
                    Vec2::new(full_sb.width(), body_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        Frame::NONE
                            .inner_margin(Margin {
                                left: 8,
                                right: 8,
                                top: 10,
                                bottom: 6,
                            })
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(tr.workspaces)
                                            .size(10.0)
                                            .strong()
                                            .color(p.text_muted),
                                    );
                                });
                                ui.add_space(6.0);

                                egui::ScrollArea::vertical()
                                    .id_salt("sidebar_ws_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let sb_hover = ctx.pointer_hover_pos();
                                        let drag_pos_sb = ui
                                            .input(|i| i.pointer.interact_pos())
                                            .or(sb_hover);
                                        let ws_count = input.workspaces.len();
                                        let mut ws_header_rects: Vec<(usize, egui::Rect)> =
                                            Vec::with_capacity(ws_count);

                                        for (ws_idx, ws) in input.workspaces.iter().enumerate() {
                                            let is_active_ws = ws_idx == input.active_workspace;
                                            let pending_count = input
                                                .pending_workspace_tabs
                                                .get(ws_idx)
                                                .copied()
                                                .unwrap_or(0);
                                            let is_dormant_ws =
                                                ws.tabs.is_empty() && pending_count == 0;
                                            let has_template = !ws.launch_template.is_empty();
                                            let ws_meta = input
                                                .workspace_tabs_meta
                                                .get(ws_idx)
                                                .map(Vec::as_slice)
                                                .unwrap_or(&[]);

                                            // Non-overlapping workspace header (34px)
                                            let (ws_rect, _) = ui.allocate_exact_size(
                                                Vec2::new(ui.available_width(), 34.0),
                                                Sense::hover(),
                                            );
                                            ws_header_rects.push((ws_idx, ws_rect));
                                            let ws_hovered = sb_hover
                                                .is_some_and(|pt| ws_rect.contains(pt));
                                            let show_play_btn =
                                                has_template && (ws_hovered || is_active_ws || is_dormant_ws);
                                            let chev_rect = egui::Rect::from_min_max(
                                                ws_rect.min,
                                                egui::pos2(ws_rect.min.x + 22.0, ws_rect.max.y),
                                            );
                                            let plus_rect = egui::Rect::from_min_max(
                                                egui::pos2(ws_rect.max.x - 24.0, ws_rect.min.y),
                                                ws_rect.max,
                                            );
                                            let play_rect = if show_play_btn {
                                                Some(egui::Rect::from_min_max(
                                                    egui::pos2(plus_rect.min.x - 22.0, ws_rect.min.y),
                                                    egui::pos2(plus_rect.min.x, ws_rect.max.y),
                                                ))
                                            } else {
                                                None
                                            };
                                            let main_right = play_rect
                                                .map_or(plus_rect.min.x, |r| r.min.x);
                                            let main_rect = egui::Rect::from_min_max(
                                                egui::pos2(chev_rect.max.x, ws_rect.min.y),
                                                egui::pos2(main_right, ws_rect.max.y),
                                            );

                                            let is_renaming_ws = state
                                                .renaming_ws
                                                .as_ref()
                                                .is_some_and(|r| r.ws_idx == ws_idx);

                                            let chev_resp = ui.interact(
                                                chev_rect,
                                                ui.scope_id().with(("ws_chev", ws_idx)),
                                                Sense::click(),
                                            );
                                            let plus_id = ui.scope_id().with(("ws_plus", ws_idx));
                                            let plus_resp =
                                                ui.interact(plus_rect, plus_id, Sense::click());
                                            let play_resp = play_rect.map(|pr| {
                                                ui.interact(
                                                    pr,
                                                    ui.scope_id().with(("ws_play", ws_idx)),
                                                    Sense::click(),
                                                )
                                            });
                                            let main_resp = ui.interact(
                                                main_rect,
                                                ui.scope_id().with(("ws_main", ws_idx)),
                                                Sense::click_and_drag(),
                                            );
                                            if main_resp.drag_started() && !is_renaming_ws {
                                                state.dragging_workspace = Some(ws_idx);
                                            }

                                            let chev_hov = chev_resp.hovered();
                                            let plus_hov = plus_resp.hovered();
                                            let play_hov = play_resp
                                                .as_ref()
                                                .is_some_and(|r| r.hovered());

                                            // 1. Background & active indicator drawn first (never over text)
                                            if is_active_ws {
                                                ui.painter().rect_filled(
                                                    ws_rect,
                                                    CornerRadius::same(7),
                                                    p.surface_card_hover,
                                                );
                                                let pill_rect = egui::Rect::from_center_size(
                                                    egui::pos2(
                                                        ws_rect.min.x + 1.5,
                                                        ws_rect.center().y,
                                                    ),
                                                    Vec2::new(2.5, 18.0),
                                                );
                                                ui.painter().rect_filled(
                                                    pill_rect,
                                                    CornerRadius::same(2),
                                                    p.accent,
                                                );
                                            } else if ws_hovered {
                                                ui.painter().rect_filled(
                                                    ws_rect,
                                                    CornerRadius::same(7),
                                                    p.surface_card,
                                                );
                                            }

                                            // 2. Chevron button
                                            let chev_inner = egui::Rect::from_center_size(
                                                chev_rect.center(),
                                                Vec2::splat(18.0),
                                            );
                                            if chev_hov {
                                                ui.painter().rect_filled(
                                                    chev_inner,
                                                    CornerRadius::same(4),
                                                    p.surface_elevated,
                                                );
                                            }
                                            let chev_col = if chev_hov {
                                                p.text_primary
                                            } else {
                                                p.text_muted
                                            };
                                            if ws.collapsed {
                                                icons::draw_chevron_right(
                                                    ui.painter(),
                                                    chev_rect.center(),
                                                    chev_col,
                                                );
                                            } else {
                                                icons::draw_chevron_down(
                                                    ui.painter(),
                                                    chev_rect.center(),
                                                    chev_col,
                                                );
                                            }

                                            // 3. Plus button (left-click default shell, right-click shell menu)
                                            let plus_inner = egui::Rect::from_center_size(
                                                plus_rect.center(),
                                                Vec2::splat(20.0),
                                            );
                                            if plus_hov {
                                                ui.painter().rect_filled(
                                                    plus_inner,
                                                    CornerRadius::same(5),
                                                    p.surface_elevated,
                                                );
                                            }
                                            let plus_col = if plus_hov {
                                                p.text_primary
                                            } else if is_active_ws || ws_hovered {
                                                p.text_secondary
                                            } else {
                                                p.text_muted
                                            };
                                            icons::draw_plus(
                                                ui.painter(),
                                                plus_rect.center(),
                                                plus_col,
                                                3.6,
                                            );

                                            if let Some(pr) = play_rect {
                                                let play_inner = egui::Rect::from_center_size(
                                                    pr.center(),
                                                    Vec2::splat(20.0),
                                                );
                                                if play_hov {
                                                    ui.painter().rect_filled(
                                                        play_inner,
                                                        CornerRadius::same(5),
                                                        p.accent_soft,
                                                    );
                                                }
                                                let play_col = if play_hov {
                                                    p.accent
                                                } else if is_dormant_ws || is_active_ws {
                                                    p.text_secondary
                                                } else {
                                                    p.text_muted
                                                };
                                                icons::draw_play(
                                                    ui.painter(),
                                                    pr.center(),
                                                    play_col,
                                                    7.5,
                                                );
                                            }

                                            // 4. Folder icon + adaptive workspace name + collapsed badge/attention dot
                                            if is_renaming_ws {
                                                if let Some(ref mut r) = state.renaming_ws {
                                                    let te_rect = egui::Rect::from_min_max(
                                                        egui::pos2(
                                                            main_rect.min.x + 2.0,
                                                            main_rect.min.y + 4.0,
                                                        ),
                                                        egui::pos2(
                                                            main_rect.max.x - 4.0,
                                                            main_rect.max.y - 4.0,
                                                        ),
                                                    );
                                                    match draw_inline_rename(
                                                        ui,
                                                        te_rect,
                                                        &mut r.buf,
                                                        &mut r.focus_pending,
                                                    ) {
                                                        InlineRenameResult::Commit => {
                                                            if let Some(name) =
                                                                resolve_ws_rename(&r.buf)
                                                            {
                                                                actions.push(
                                                                    UiAction::RenameWorkspace {
                                                                        idx: ws_idx,
                                                                        name,
                                                                    },
                                                                );
                                                            }
                                                            state.renaming_ws = None;
                                                        }
                                                        InlineRenameResult::Cancel => {
                                                            state.renaming_ws = None;
                                                        }
                                                        InlineRenameResult::Editing => {}
                                                    }
                                                }
                                            } else {
                                                icons::draw_folder(
                                                    ui.painter(),
                                                    egui::pos2(
                                                        main_rect.min.x + 8.0,
                                                        main_rect.center().y,
                                                    ),
                                                    if is_active_ws {
                                                        p.accent
                                                    } else {
                                                        p.text_muted
                                                    },
                                                );

                                                let mut name_right = main_rect.max.x - 4.0;
                                                if is_dormant_ws {
                                                    let badge_font = egui::FontId::proportional(9.6);
                                                    let galley = ui.painter().layout_no_wrap(
                                                        tr.ws_dormant_badge.to_string(),
                                                        badge_font.clone(),
                                                        p.text_muted,
                                                    );
                                                    let badge_w = (galley.size().x + 10.0).max(28.0);
                                                    let badge_rect = egui::Rect::from_center_size(
                                                        egui::pos2(
                                                            main_rect.max.x - badge_w * 0.5 - 2.0,
                                                            main_rect.center().y,
                                                        ),
                                                        Vec2::new(badge_w, 16.0),
                                                    );
                                                    ui.painter().rect_filled(
                                                        badge_rect,
                                                        CornerRadius::same(4),
                                                        p.keycap_bg,
                                                    );
                                                    ui.painter().text(
                                                        badge_rect.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        tr.ws_dormant_badge,
                                                        badge_font,
                                                        p.text_muted,
                                                    );
                                                    name_right = badge_rect.min.x - 6.0;
                                                } else if pending_count > 0 {
                                                    let count_str = pending_count.to_string();
                                                    let badge_w =
                                                        (count_str.len() as f32 * 6.5 + 10.0)
                                                            .max(18.0);
                                                    let badge_rect = egui::Rect::from_center_size(
                                                        egui::pos2(
                                                            main_rect.max.x - badge_w * 0.5 - 2.0,
                                                            main_rect.center().y,
                                                        ),
                                                        Vec2::new(badge_w, 16.0),
                                                    );
                                                    ui.painter().rect_filled(
                                                        badge_rect,
                                                        CornerRadius::same(4),
                                                        p.keycap_bg,
                                                    );
                                                    ui.painter().text(
                                                        badge_rect.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        &count_str,
                                                        egui::FontId::proportional(10.0),
                                                        p.text_muted,
                                                    );
                                                    name_right = badge_rect.min.x - 6.0;
                                                } else if ws.collapsed {
                                                    let has_waiting = ws_meta.iter().any(|m| {
                                                        m.agent_state == AgentState::WaitingApproval
                                                    });
                                                    let has_unread = ws_meta.iter().any(|m| {
                                                        m.unread_attention
                                                            && m.agent_state == AgentState::Completed
                                                    });
                                                    let has_error = ws_meta.iter().any(|m| {
                                                        m.exited || m.agent_state == AgentState::Error
                                                    });

                                                    let count_str = ws.tabs.len().to_string();
                                                    let badge_w =
                                                        (count_str.len() as f32 * 6.5 + 10.0)
                                                            .max(18.0);
                                                    let badge_rect = egui::Rect::from_center_size(
                                                        egui::pos2(
                                                            main_rect.max.x - badge_w * 0.5 - 2.0,
                                                            main_rect.center().y,
                                                        ),
                                                        Vec2::new(badge_w, 16.0),
                                                    );
                                                    ui.painter().rect_filled(
                                                        badge_rect,
                                                        CornerRadius::same(4),
                                                        p.keycap_bg,
                                                    );
                                                    ui.painter().text(
                                                        badge_rect.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        &count_str,
                                                        egui::FontId::proportional(10.0),
                                                        p.text_muted,
                                                    );
                                                    name_right = badge_rect.min.x - 6.0;

                                                    if has_waiting || has_unread || has_error {
                                                        let dot_col = if has_waiting {
                                                            Color32::from_rgb(238, 179, 72)
                                                        } else if has_error {
                                                            p.toast_err
                                                        } else {
                                                            p.toast_fg
                                                        };
                                                        let dot_x = name_right - 3.0;
                                                        ui.painter().circle_filled(
                                                            egui::pos2(dot_x, main_rect.center().y),
                                                            3.0,
                                                            dot_col,
                                                        );
                                                        name_right = dot_x - 7.0;
                                                    }
                                                }

                                                let name_font = egui::FontId::proportional(12.6);
                                                let name_max_w =
                                                    (name_right - (main_rect.min.x + 20.0)).max(24.0);
                                                let ws_label = truncate_to_width(
                                                    ui.painter(),
                                                    &ws.name,
                                                    name_font.clone(),
                                                    name_max_w,
                                                );
                                                ui.painter().text(
                                                    egui::pos2(
                                                        main_rect.min.x + 20.0,
                                                        main_rect.center().y,
                                                    ),
                                                    egui::Align2::LEFT_CENTER,
                                                    ws_label,
                                                    name_font,
                                                    if is_active_ws {
                                                        p.text_primary
                                                    } else {
                                                        p.text_secondary
                                                    },
                                                );
                                            }

                                            // 5. Header actions
                                            let plus_resp = plus_resp
                                                .on_hover_text(tr.sidebar_new_tab_tooltip);
                                            let play_clicked = play_resp.is_some_and(|r| {
                                                r.on_hover_text(tr.ws_launch_template_tooltip)
                                                    .clicked()
                                            });
                                            if chev_resp.clicked() {
                                                actions.push(UiAction::ToggleWorkspaceCollapsed(
                                                    ws_idx,
                                                ));
                                            } else if play_clicked {
                                                actions.push(UiAction::LaunchWorkspaceTemplate(
                                                    ws_idx,
                                                ));
                                            } else if plus_resp.clicked() {
                                                actions.push(UiAction::NewTabInWorkspace {
                                                    ws_idx,
                                                    shell_id: None,
                                                });
                                            } else if main_resp.clicked() && !is_renaming_ws {
                                                actions.push(UiAction::SelectWorkspace(ws_idx));
                                            }
                                            if pending_count > 0 {
                                                main_resp.clone().on_hover_text(tr.ws_pending_tooltip);
                                            }

                                            plus_resp.context_menu(|ui| {
                                                ui.set_min_width(176.0);
                                                ui.label(
                                                    RichText::new(tr.profiles)
                                                        .size(9.5)
                                                        .strong()
                                                        .color(p.text_muted),
                                                );
                                                ui.add_space(2.0);
                                                for sh in input.shells {
                                                    if ui.button(&sh.name).clicked() {
                                                        actions.push(UiAction::NewTabInWorkspace {
                                                            ws_idx,
                                                            shell_id: Some(sh.id.clone()),
                                                        });
                                                        ui.close();
                                                    }
                                                }
                                            });

                                            main_resp.context_menu(|ui| {
                                                if ui.button(tr.menu_edit_workspace).clicked() {
                                                    actions.push(UiAction::OpenEditWorkspace(
                                                        ws_idx,
                                                    ));
                                                    ui.close();
                                                }
                                                if ui.button(tr.menu_rename).clicked() {
                                                    state.renaming_ws = Some(RenameWsState {
                                                        ws_idx,
                                                        buf: ws.name.clone(),
                                                        focus_pending: true,
                                                    });
                                                    ui.close();
                                                }
                                                if ui.button(tr.menu_new_terminal_here).clicked() {
                                                    actions.push(UiAction::NewTabInWorkspace {
                                                        ws_idx,
                                                        shell_id: None,
                                                    });
                                                    ui.close();
                                                }
                                                if has_template {
                                                    let lbl = i18n::dormant_launch_template_label(
                                                        input.locale,
                                                        ws.launch_template.len(),
                                                    );
                                                    if ui.button(lbl).clicked() {
                                                        actions.push(
                                                            UiAction::LaunchWorkspaceTemplate(
                                                                ws_idx,
                                                            ),
                                                        );
                                                        ui.close();
                                                    }
                                                }
                                                if !ws.tabs.is_empty()
                                                    && ui.button(tr.menu_save_template).clicked()
                                                {
                                                    actions.push(
                                                        UiAction::SaveWorkspaceTemplateFromCurrent(
                                                            ws_idx,
                                                        ),
                                                    );
                                                    ui.close();
                                                }
                                                if (!ws.tabs.is_empty() || pending_count > 0)
                                                    && ui.button(tr.menu_close_all_tabs).clicked()
                                                {
                                                    actions.push(
                                                        UiAction::CloseAllTabsInWorkspace(
                                                            ws_idx,
                                                        ),
                                                    );
                                                    ui.close();
                                                }
                                                if ui.button(tr.menu_open_in_explorer).clicked() {
                                                    actions.push(UiAction::OpenInExplorer(
                                                        ws.root_dir.clone(),
                                                    ));
                                                    ui.close();
                                                }
                                                if ws_count > 1 {
                                                    ui.separator();
                                                    if ui.button(tr.menu_remove_workspace).clicked()
                                                    {
                                                        actions
                                                            .push(UiAction::DeleteWorkspace(ws_idx));
                                                        ui.close();
                                                    }
                                                }
                                            });

                                            // 6. Expanded terminal cards (available for ANY workspace!)
                                            if !ws.collapsed {
                                                ui.add_space(3.0);
                                                let mut tab_card_rects: Vec<(usize, egui::Rect)> =
                                                    Vec::with_capacity(ws.tabs.len());

                                                for (t_idx, tab) in ws.tabs.iter().enumerate() {
                                                    let is_active_tab =
                                                        is_active_ws && t_idx == ws.active_tab;
                                                    let fallback_title = tab.display_title();
                                                    let meta = ws_meta.get(t_idx);
                                                    let title_text = meta
                                                        .map(|m| m.display_title.as_str())
                                                        .unwrap_or(fallback_title);
                                                    let subtitle_text = meta
                                                        .map(|m| m.subtitle.as_str())
                                                        .unwrap_or("");
                                                    let tab_kind = meta
                                                        .map(|m| m.shell_kind)
                                                        .unwrap_or(input.active_shell_kind);
                                                    let agent_state = meta
                                                        .map(|m| m.agent_state)
                                                        .unwrap_or(AgentState::Idle);
                                                    let unread =
                                                        meta.is_some_and(|m| m.unread_attention);
                                                    let exited = meta.is_some_and(|m| m.exited);
                                                    let is_agent =
                                                        meta.is_some_and(|m| m.is_agent);
                                                    let can_rename =
                                                        meta.is_none_or(|m| m.can_rename);
                                                    let has_custom =
                                                        meta.is_some_and(|m| m.has_custom_title);

                                                    let (slot_rect, _) = ui.allocate_exact_size(
                                                        Vec2::new(ui.available_width(), 44.0),
                                                        Sense::hover(),
                                                    );
                                                    let card_rect = egui::Rect::from_min_max(
                                                        egui::pos2(
                                                            slot_rect.min.x + 8.0,
                                                            slot_rect.min.y + 1.0,
                                                        ),
                                                        egui::pos2(
                                                            slot_rect.max.x,
                                                            slot_rect.max.y - 1.0,
                                                        ),
                                                    );
                                                    tab_card_rects.push((t_idx, card_rect));

                                                    let close_rect = egui::Rect::from_center_size(
                                                        egui::pos2(
                                                            card_rect.max.x - 14.0,
                                                            card_rect.min.y + 14.0,
                                                        ),
                                                        Vec2::splat(20.0),
                                                    );
                                                    let main_card_rect = egui::Rect::from_min_max(
                                                        card_rect.min,
                                                        egui::pos2(
                                                            close_rect.min.x,
                                                            card_rect.max.y,
                                                        ),
                                                    );

                                                    let card_hovered = sb_hover
                                                        .is_some_and(|pt| card_rect.contains(pt));
                                                    let show_close = is_active_tab || card_hovered;
                                                    let is_dragging_this =
                                                        state.dragging_sidebar_tab
                                                            == Some((ws_idx, t_idx));

                                                    let is_renaming_tab = can_rename
                                                        && state.renaming_tab.as_ref().is_some_and(
                                                            |r| {
                                                                r.ws_idx == ws_idx
                                                                    && r.tab_idx == t_idx
                                                                    && r.in_sidebar
                                                            },
                                                        );

                                                    let row_resp = ui.interact(
                                                        main_card_rect,
                                                        ui.scope_id()
                                                            .with(("sb_tab_card", ws_idx, t_idx)),
                                                        Sense::click_and_drag(),
                                                    );
                                                    let close_resp = if show_close {
                                                        Some(ui.interact(
                                                            close_rect,
                                                            ui.scope_id().with((
                                                                "sb_tab_close",
                                                                ws_idx,
                                                                t_idx,
                                                            )),
                                                            Sense::click(),
                                                        ))
                                                    } else {
                                                        None
                                                    };
                                                    let close_hov = close_resp
                                                        .as_ref()
                                                        .is_some_and(|r| r.hovered());

                                                    // Background & border FIRST
                                                    if is_dragging_this {
                                                        ui.painter().rect_filled(
                                                            card_rect,
                                                            CornerRadius::same(7),
                                                            p.accent_soft,
                                                        );
                                                        ui.painter().rect_stroke(
                                                            card_rect,
                                                            CornerRadius::same(7),
                                                            Stroke::new(
                                                                1.0,
                                                                p.accent.linear_multiply(0.75),
                                                            ),
                                                            egui::StrokeKind::Inside,
                                                        );
                                                    } else if is_active_tab {
                                                        ui.painter().rect_filled(
                                                            card_rect,
                                                            CornerRadius::same(7),
                                                            p.accent_soft,
                                                        );
                                                        ui.painter().rect_stroke(
                                                            card_rect,
                                                            CornerRadius::same(7),
                                                            Stroke::new(
                                                                1.0,
                                                                p.accent.linear_multiply(0.45),
                                                            ),
                                                            egui::StrokeKind::Inside,
                                                        );
                                                    } else if card_hovered {
                                                        ui.painter().rect_filled(
                                                            card_rect,
                                                            CornerRadius::same(7),
                                                            p.surface_card_hover,
                                                        );
                                                    } else {
                                                        ui.painter().rect_filled(
                                                            card_rect,
                                                            CornerRadius::same(7),
                                                            Color32::TRANSPARENT,
                                                        );
                                                    }

                                                    // Row 1: status dot (or shell icon for idle non-agent) + adaptive title + close button
                                                    let row1_y = card_rect.min.y + 14.0;
                                                    let row2_y = card_rect.min.y + 30.0;
                                                    let icon_cx = card_rect.min.x + 13.0;
                                                    if is_agent
                                                        || exited
                                                        || agent_state != AgentState::Idle
                                                    {
                                                        draw_status_dot(
                                                            &ctx,
                                                            ui.painter(),
                                                            egui::pos2(icon_cx, row1_y),
                                                            agent_state,
                                                            unread,
                                                            exited,
                                                            &p,
                                                        );
                                                    } else {
                                                        icons::draw_shell_icon(
                                                            ui.painter(),
                                                            egui::pos2(icon_cx, row1_y),
                                                            tab_kind,
                                                            if is_active_tab {
                                                                shell_accent(tab_kind, &p)
                                                            } else {
                                                                p.text_muted
                                                            },
                                                        );
                                                    }

                                                    let title_left = card_rect.min.x + 25.0;
                                                    let title_right = if show_close {
                                                        close_rect.min.x - 3.0
                                                    } else {
                                                        card_rect.max.x - 8.0
                                                    };
                                                    let title_rect = egui::Rect::from_min_max(
                                                        egui::pos2(title_left, card_rect.min.y + 4.0),
                                                        egui::pos2(
                                                            title_right,
                                                            card_rect.min.y + 24.0,
                                                        ),
                                                    );

                                                    if is_renaming_tab {
                                                        if let Some(ref mut r) = state.renaming_tab
                                                        {
                                                            match draw_inline_rename(
                                                                ui,
                                                                title_rect,
                                                                &mut r.buf,
                                                                &mut r.focus_pending,
                                                            ) {
                                                                InlineRenameResult::Commit => {
                                                                    actions.push(
                                                                        UiAction::RenameTabInWorkspace {
                                                                            ws_idx,
                                                                            tab_idx: t_idx,
                                                                            title: resolve_tab_rename(&r.buf),
                                                                        },
                                                                    );
                                                                    state.renaming_tab = None;
                                                                }
                                                                InlineRenameResult::Cancel => {
                                                                    state.renaming_tab = None;
                                                                }
                                                                InlineRenameResult::Editing => {}
                                                            }
                                                        }
                                                    } else {
                                                        let title_font =
                                                            egui::FontId::proportional(12.2);
                                                        let max_title_w =
                                                            (title_right - title_left).max(20.0);
                                                        let rendered_title = truncate_to_width(
                                                            ui.painter(),
                                                            title_text,
                                                            title_font.clone(),
                                                            max_title_w,
                                                        );
                                                        let title_col = if exited {
                                                            p.text_muted.linear_multiply(0.8)
                                                        } else if is_active_tab
                                                            || (unread
                                                                && agent_state
                                                                    == AgentState::Completed)
                                                        {
                                                            p.text_primary
                                                        } else {
                                                            p.text_secondary
                                                        };
                                                        ui.painter().text(
                                                            egui::pos2(title_left, row1_y),
                                                            egui::Align2::LEFT_CENTER,
                                                            rendered_title,
                                                            title_font,
                                                            title_col,
                                                        );
                                                    }

                                                    // Row 2: concise subtitle (`agy · 运行中` / `pwsh · aeterm`)
                                                    let sub_font = egui::FontId::proportional(10.5);
                                                    let sub_max_w =
                                                        (card_rect.max.x - 8.0 - title_left)
                                                            .max(20.0);
                                                    let rendered_sub = truncate_to_width(
                                                        ui.painter(),
                                                        subtitle_text,
                                                        sub_font.clone(),
                                                        sub_max_w,
                                                    );
                                                    let sub_col = if exited
                                                        || agent_state == AgentState::Error
                                                    {
                                                        p.toast_err
                                                    } else if agent_state
                                                        == AgentState::WaitingApproval
                                                    {
                                                        Color32::from_rgb(238, 179, 72)
                                                    } else if unread
                                                        && agent_state == AgentState::Completed
                                                    {
                                                        p.toast_fg
                                                    } else if agent_state == AgentState::Running
                                                        && is_agent
                                                    {
                                                        p.accent
                                                    } else {
                                                        p.text_muted
                                                    };
                                                    ui.painter().text(
                                                        egui::pos2(title_left, row2_y),
                                                        egui::Align2::LEFT_CENTER,
                                                        rendered_sub,
                                                        sub_font,
                                                        sub_col,
                                                    );

                                                    // Close button foreground
                                                    if show_close {
                                                        if close_hov {
                                                            ui.painter().rect_filled(
                                                                close_rect,
                                                                CornerRadius::same(4),
                                                                p.surface_elevated,
                                                            );
                                                        }
                                                        icons::draw_close(
                                                            ui.painter(),
                                                            close_rect.center(),
                                                            if close_hov {
                                                                p.text_primary
                                                            } else {
                                                                p.text_muted
                                                            },
                                                            3.1,
                                                        );
                                                    }

                                                    let close_clicked = close_resp
                                                        .is_some_and(|r| r.clicked());
                                                    if !is_renaming_tab && row_resp.drag_started() {
                                                        state.dragging_sidebar_tab =
                                                            Some((ws_idx, t_idx));
                                                    }

                                                    if close_clicked || row_resp.middle_clicked() {
                                                        actions.push(
                                                            UiAction::CloseTabInWorkspace {
                                                                ws_idx,
                                                                tab_idx: t_idx,
                                                            },
                                                        );
                                                    } else if row_resp.double_clicked()
                                                        && !is_renaming_tab
                                                        && can_rename
                                                    {
                                                        state.renaming_tab = Some(RenameTabState {
                                                            ws_idx,
                                                            tab_idx: t_idx,
                                                            buf: tab.display_title().to_string(),
                                                            in_sidebar: true,
                                                            focus_pending: true,
                                                        });
                                                    } else if row_resp.clicked() && !is_renaming_tab
                                                    {
                                                        actions.push(
                                                            UiAction::SelectWorkspaceTab {
                                                                ws_idx,
                                                                tab_idx: t_idx,
                                                            },
                                                        );
                                                    }

                                                    let row_resp = if !is_renaming_tab
                                                        && state.dragging_sidebar_tab.is_none()
                                                    {
                                                        if subtitle_text.is_empty() {
                                                            row_resp.on_hover_text(title_text)
                                                        } else {
                                                            row_resp.on_hover_text(format!(
                                                                "{title_text}\n{subtitle_text}"
                                                            ))
                                                        }
                                                    } else {
                                                        row_resp
                                                    };

                                                    let tab_title_owned = title_text.to_string();
                                                    row_resp.context_menu(|ui| {
                                                        show_tab_context_menu(
                                                            ui,
                                                            ws_idx,
                                                            t_idx,
                                                            ws.tabs.len(),
                                                            &tab_title_owned,
                                                            can_rename,
                                                            has_custom,
                                                            true,
                                                            tr,
                                                            state,
                                                            &mut actions,
                                                        );
                                                    });
                                                }

                                                // Intra-workspace sidebar drag-to-reorder
                                                if let Some((drag_ws, from_idx)) =
                                                    state.dragging_sidebar_tab
                                                {
                                                    if drag_ws == ws_idx {
                                                        if let Some(dp) = drag_pos_sb {
                                                            let mut insert_pos =
                                                                tab_card_rects.len();
                                                            for (pos_i, &(_, r)) in
                                                                tab_card_rects.iter().enumerate()
                                                            {
                                                                if dp.y < r.center().y {
                                                                    insert_pos = pos_i;
                                                                    break;
                                                                }
                                                            }
                                                            if !tab_card_rects.is_empty() {
                                                                let line_y = if let Some(&(_, r)) =
                                                                    tab_card_rects.get(insert_pos)
                                                                {
                                                                    r.min.y - 1.0
                                                                } else {
                                                                    tab_card_rects
                                                                        .last()
                                                                        .unwrap()
                                                                        .1
                                                                        .max
                                                                        .y
                                                                        + 1.0
                                                                };
                                                                let lx = tab_card_rects[0].1.min.x;
                                                                let rx = tab_card_rects[0].1.max.x;
                                                                ui.painter().line_segment(
                                                                    [
                                                                        egui::pos2(lx, line_y),
                                                                        egui::pos2(rx, line_y),
                                                                    ],
                                                                    Stroke::new(2.0, p.accent),
                                                                );
                                                            }
                                                            if !ui.input(|i| {
                                                                i.pointer.primary_down()
                                                            }) {
                                                                let to_idx =
                                                                    if insert_pos > from_idx {
                                                                        insert_pos - 1
                                                                    } else {
                                                                        insert_pos
                                                                    };
                                                                if to_idx != from_idx
                                                                    && to_idx < tab_card_rects.len()
                                                                {
                                                                    actions.push(
                                                                        UiAction::MoveTabInWorkspace {
                                                                            ws_idx,
                                                                            from: from_idx,
                                                                            to: to_idx,
                                                                        },
                                                                    );
                                                                }
                                                                state.dragging_sidebar_tab = None;
                                                            }
                                                        } else if !ui
                                                            .input(|i| i.pointer.primary_down())
                                                        {
                                                            state.dragging_sidebar_tab = None;
                                                        }
                                                    }
                                                }
                                            }
                                            ui.add_space(7.0);
                                        }

                                        // Workspace drag-to-reorder drop indicator & commit
                                        if let Some(from_ws) = state.dragging_workspace {
                                            if let Some(pos) = drag_pos_sb {
                                                let mut insert_pos = ws_header_rects.len();
                                                for (i, &(_, rect)) in
                                                    ws_header_rects.iter().enumerate()
                                                {
                                                    if pos.y < rect.center().y {
                                                        insert_pos = i;
                                                        break;
                                                    }
                                                }
                                                if !ws_header_rects.is_empty() {
                                                    let line_y = if let Some(&(_, r)) =
                                                        ws_header_rects.get(insert_pos)
                                                    {
                                                        r.min.y - 2.0
                                                    } else {
                                                        ws_header_rects.last().unwrap().1.max.y
                                                            + 2.0
                                                    };
                                                    let lx = ws_header_rects[0].1.min.x;
                                                    let rx = ws_header_rects[0].1.max.x;
                                                    ui.painter().line_segment(
                                                        [
                                                            egui::pos2(lx, line_y),
                                                            egui::pos2(rx, line_y),
                                                        ],
                                                        Stroke::new(2.0, p.accent),
                                                    );
                                                }
                                                if !ui.input(|i| i.pointer.primary_down()) {
                                                    let to_ws = if insert_pos > from_ws {
                                                        insert_pos - 1
                                                    } else {
                                                        insert_pos
                                                    };
                                                    if to_ws != from_ws
                                                        && to_ws < ws_header_rects.len()
                                                    {
                                                        actions.push(UiAction::MoveWorkspace {
                                                            from: from_ws,
                                                            to: to_ws,
                                                        });
                                                    }
                                                    state.dragging_workspace = None;
                                                }
                                            } else if !ui.input(|i| i.pointer.primary_down()) {
                                                state.dragging_workspace = None;
                                            }
                                        }
                                    });
                            });
                    },
                );

                // Sidebar Footer: single sleek 3-icon toolbar (New Workspace | Commands | Settings)
                let ftr_rect = egui::Rect::from_min_max(
                    egui::pos2(full_sb.min.x, full_sb.max.y - SIDEBAR_FOOTER_HEIGHT),
                    full_sb.max,
                );
                ui.painter().line_segment(
                    [
                        egui::pos2(ftr_rect.min.x + 8.0, ftr_rect.min.y + 0.5),
                        egui::pos2(ftr_rect.max.x - 8.0, ftr_rect.min.y + 0.5),
                    ],
                    Stroke::new(1.0, p.border_subtle),
                );
                let btn_gap = 6.0;
                let btn_w = (ftr_rect.width() - 16.0 - btn_gap * 2.0) / 3.0;
                let btn_h = 26.0;
                let btn_y = ftr_rect.center().y - btn_h * 0.5;
                let footer_buttons = [
                    ("sb_ftr_new_ws", tr.sidebar_new_workspace, 0usize),
                    ("sb_ftr_commands", tr.commands, 1usize),
                    ("sb_ftr_settings", tr.settings, 2usize),
                ];
                for (id_name, tooltip, idx) in footer_buttons {
                    let bx = ftr_rect.min.x + 8.0 + idx as f32 * (btn_w + btn_gap);
                    let brect = egui::Rect::from_min_size(
                        egui::pos2(bx, btn_y),
                        Vec2::new(btn_w, btn_h),
                    );
                    let hov = hdr_hover.is_some_and(|pt| brect.contains(pt));
                    let resp = ui.interact(brect, Id::unique(id_name), Sense::click());
                    if hov {
                        ui.painter().rect_filled(
                            brect,
                            CornerRadius::same(6),
                            p.surface_card_hover,
                        );
                    }
                    let fg = if hov { p.text_primary } else { p.text_muted };
                    match idx {
                        0 => icons::draw_folder_plus(ui.painter(), brect.center(), fg),
                        1 => icons::draw_palette(ui.painter(), brect.center(), fg),
                        _ => icons::draw_settings(ui.painter(), brect.center(), fg),
                    }
                    if resp.on_hover_text(tooltip).clicked() {
                        match idx {
                            0 => {
                                state.show_new_workspace = true;
                                state.new_ws_focus_pending = true;
                                state.new_ws_name.clear();
                                state.new_ws_name_edited = false;
                                state.new_ws_error = None;
                                state.new_ws_dir = sanitize_dir_path(input.active_cwd)
                                    .to_string_lossy()
                                    .to_string();
                            }
                            1 => actions.push(UiAction::OpenPalette),
                            _ => actions.push(UiAction::ToggleSettings),
                        }
                    }
                }
            });
        sidebar_rect_opt = Some(sb_resp.response.rect);
    }

    // Sidebar right-edge drag resize handle (overlays the hairline border smoothly)
    if let Some(sb_rect) = sidebar_rect_opt {
        let handle_rect = egui::Rect::from_min_max(
            egui::pos2(sb_rect.max.x - 3.0, sb_rect.min.y),
            egui::pos2(sb_rect.max.x + 3.0, sb_rect.max.y),
        );
        let h_resp = ui.interact(
            handle_rect,
            Id::unique("sidebar_resize_handle"),
            Sense::drag(),
        );
        if h_resp.hovered() || h_resp.dragged() {
            ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
            ui.painter().line_segment(
                [
                    egui::pos2(sb_rect.max.x - 0.5, sb_rect.min.y),
                    egui::pos2(sb_rect.max.x - 0.5, sb_rect.max.y),
                ],
                Stroke::new(2.0, p.accent),
            );
        }
        if h_resp.dragged() {
            state.resizing_sidebar = true;
            if let Some(pos) = ctx.pointer_interact_pos() {
                let new_w = (pos.x - sb_rect.min.x).clamp(SIDEBAR_MIN_W, SIDEBAR_MAX_W);
                actions.push(UiAction::ResizeSidebar(new_w));
            }
        } else if state.resizing_sidebar {
            state.resizing_sidebar = false;
            actions.push(UiAction::SaveSidebarWidth);
        }
    }

    // ─── 2. Aligned Right Topbar (Strictly Above Terminal Viewport) ──────────
    egui::Panel::top("aeterm_topbar")
        .exact_size(TOP_BAR_HEIGHT)
        .frame(Frame::NONE.fill(p.topbar_bg).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let full_rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    egui::pos2(full_rect.min.x, full_rect.max.y - 0.5),
                    egui::pos2(full_rect.max.x, full_rect.max.y - 0.5),
                ],
                Stroke::new(1.0, p.border_subtle),
            );

            let hover_pos = ctx.pointer_hover_pos();
            let drag_pos = ui.input(|i| i.pointer.interact_pos()).or(hover_pos);

            let right_chrome_w = CAPTION_BTN_WIDTH * 3.0 + 4.0;
            let mut left_x = full_rect.min.x + 12.0;

            // Right-aligned caption buttons (exact pixel-positioned)
            let close_btn = egui::Rect::from_min_size(
                egui::pos2(full_rect.max.x - CAPTION_BTN_WIDTH, full_rect.min.y),
                Vec2::new(CAPTION_BTN_WIDTH, TOP_BAR_HEIGHT),
            );
            let max_btn = egui::Rect::from_min_size(
                egui::pos2(close_btn.min.x - CAPTION_BTN_WIDTH, full_rect.min.y),
                Vec2::new(CAPTION_BTN_WIDTH, TOP_BAR_HEIGHT),
            );
            let min_btn = egui::Rect::from_min_size(
                egui::pos2(max_btn.min.x - CAPTION_BTN_WIDTH, full_rect.min.y),
                Vec2::new(CAPTION_BTN_WIDTH, TOP_BAR_HEIGHT),
            );
            let mut right_limit = min_btn.min.x - 6.0;
            let mut drag_start = left_x;
            let show_cwd_pill = false;
            let cwd_label = String::new();
            let cwd_pill_w = 0.0;

            if input.show_sidebar {
                // Ultra-minimal Context Header (sidebar is the single navigation source of truth).
                // Right-side utility buttons: Command Palette | Find
                let pal_rect = egui::Rect::from_center_size(
                    egui::pos2(right_limit - 14.0, full_rect.center().y),
                    Vec2::splat(PILL_HEIGHT),
                );
                let pal_hov = hover_pos.is_some_and(|pt| pal_rect.contains(pt));
                let pal_resp = ui.interact(
                    pal_rect,
                    Id::unique("topbar_ctx_palette"),
                    Sense::click(),
                );
                if pal_hov {
                    ui.painter().rect_filled(
                        pal_rect,
                        CornerRadius::same(7),
                        p.surface_card_hover,
                    );
                }
                icons::draw_palette(
                    ui.painter(),
                    pal_rect.center(),
                    if pal_hov { p.text_primary } else { p.text_muted },
                );
                if pal_resp.on_hover_text(tr.topbar_palette_tooltip).clicked() {
                    actions.push(UiAction::OpenPalette);
                }
                right_limit = pal_rect.min.x - 4.0;

                let find_rect = egui::Rect::from_center_size(
                    egui::pos2(right_limit - 14.0, full_rect.center().y),
                    Vec2::splat(PILL_HEIGHT),
                );
                let find_hov = hover_pos.is_some_and(|pt| find_rect.contains(pt));
                let find_resp =
                    ui.interact(find_rect, Id::unique("topbar_ctx_find"), Sense::click());
                if find_hov {
                    ui.painter().rect_filled(
                        find_rect,
                        CornerRadius::same(7),
                        p.surface_card_hover,
                    );
                }
                icons::draw_search(
                    ui.painter(),
                    find_rect.center(),
                    if find_hov { p.text_primary } else { p.text_muted },
                );
                if find_resp.on_hover_text(tr.topbar_find_tooltip).clicked() {
                    actions.push(UiAction::OpenFind);
                }
                right_limit = find_rect.min.x - 10.0;

                // Left context breadcrumb: Workspace Name · Active Tab Title (or Dormant badge)
                if let Some(ws) = input.workspaces.get(input.active_workspace) {
                    let avail_w = (right_limit - left_x).max(80.0);
                    icons::draw_folder(
                        ui.painter(),
                        egui::pos2(left_x + 6.0, full_rect.center().y),
                        p.accent,
                    );
                    let mut x = left_x + 20.0;
                    let ws_font = egui::FontId::proportional(12.6);
                    let ws_text = truncate_to_width(
                        ui.painter(),
                        &ws.name,
                        ws_font.clone(),
                        (avail_w * 0.42).max(60.0),
                    );
                    let ws_galley = ui.painter().layout_no_wrap(
                        ws_text.clone(),
                        ws_font,
                        p.text_primary,
                    );
                    let ws_w = ws_galley.size().x;
                    ui.painter().galley(
                        egui::pos2(x, full_rect.center().y - ws_galley.size().y * 0.5),
                        ws_galley,
                        p.text_primary,
                    );
                    x += ws_w + 8.0;

                    if let Some(active_tab) = ws.current_tab() {
                        let sep_galley = ui.painter().layout_no_wrap(
                            "·".to_string(),
                            egui::FontId::proportional(13.0),
                            p.text_muted,
                        );
                        ui.painter().galley(
                            egui::pos2(x, full_rect.center().y - sep_galley.size().y * 0.5),
                            sep_galley,
                            p.text_muted,
                        );
                        x += 12.0;

                        let meta = input
                            .workspace_tabs_meta
                            .get(input.active_workspace)
                            .and_then(|v| v.get(ws.active_tab));
                        if let Some(m) = meta {
                            if m.is_agent || m.exited || m.agent_state == AgentState::Error {
                                draw_status_dot(
                                    &ctx,
                                    ui.painter(),
                                    egui::pos2(x + 4.0, full_rect.center().y),
                                    m.agent_state,
                                    m.unread_attention,
                                    m.exited,
                                    &p,
                                );
                                x += 14.0;
                            }
                        }
                        let title_raw = meta
                            .map(|m| m.display_title.as_str())
                            .unwrap_or_else(|| active_tab.display_title());
                        let rem_w = (right_limit - x).max(40.0);
                        let title_font = egui::FontId::proportional(12.4);
                        let tab_label = truncate_to_width(
                            ui.painter(),
                            title_raw,
                            title_font.clone(),
                            rem_w,
                        );
                        let tab_galley =
                            ui.painter()
                                .layout_no_wrap(tab_label, title_font, p.text_secondary);
                        let tw = tab_galley.size().x;
                        ui.painter().galley(
                            egui::pos2(x, full_rect.center().y - tab_galley.size().y * 0.5),
                            tab_galley,
                            p.text_secondary,
                        );
                        x += tw;
                    } else {
                        let badge_font = egui::FontId::proportional(10.0);
                        let badge_galley = ui.painter().layout_no_wrap(
                            tr.ws_dormant_badge.to_string(),
                            badge_font.clone(),
                            p.text_muted,
                        );
                        let bw = (badge_galley.size().x + 12.0).max(42.0);
                        let badge_rect = egui::Rect::from_min_size(
                            egui::pos2(x, full_rect.center().y - 9.0),
                            Vec2::new(bw, 18.0),
                        );
                        ui.painter().rect_filled(
                            badge_rect,
                            CornerRadius::same(5),
                            p.keycap_bg,
                        );
                        ui.painter().text(
                            badge_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            tr.ws_dormant_badge,
                            badge_font,
                            p.text_muted,
                        );
                        x = badge_rect.max.x;
                    }
                    drag_start = x + 10.0;
                }
            } else {
                // Sidebar collapsed fallback: restore expand button + top Tab strip
                left_x = full_rect.min.x + 8.0;
                let sb_btn = egui::Rect::from_center_size(
                    egui::pos2(left_x + 14.0, full_rect.center().y),
                    Vec2::splat(PILL_HEIGHT),
                );
                let hov = hover_pos.is_some_and(|pt| sb_btn.contains(pt));
                let resp = ui.interact(sb_btn, Id::unique("topbar_expand_sb"), Sense::click());
                if hov {
                    ui.painter()
                        .rect_filled(sb_btn, CornerRadius::same(7), p.surface_card_hover);
                }
                icons::draw_sidebar_toggle(
                    ui.painter(),
                    sb_btn.center(),
                    if hov { p.text_primary } else { p.text_muted },
                    false,
                );
                if resp.on_hover_text(tr.topbar_show_sidebar_tooltip).clicked() {
                    actions.push(UiAction::ToggleSidebar);
                }
                left_x += 34.0;

                let plus_split_w = 54.0;
                let min_drag_w = 24.0;
                let max_tab_strip_w = (full_rect.max.x
                    - right_chrome_w
                    - plus_split_w
                    - min_drag_w
                    - left_x)
                    .max(120.0);

                let mut strip_end_x = left_x;
                if let Some(ws) = input.workspaces.get(input.active_workspace) {
                    if ws.tabs.is_empty() {
                        icons::draw_folder(
                            ui.painter(),
                            egui::pos2(left_x + 8.0, full_rect.center().y),
                            p.text_muted,
                        );
                        let label = format!("{} · {}", ws.name, tr.ws_dormant_badge);
                        let font = egui::FontId::proportional(12.2);
                        let galley = ui.painter().layout_no_wrap(label, font, p.text_secondary);
                        let w = galley.size().x.min(max_tab_strip_w);
                        ui.painter().galley(
                            egui::pos2(left_x + 22.0, full_rect.center().y - galley.size().y * 0.5),
                            galley,
                            p.text_secondary,
                        );
                        strip_end_x = left_x + 26.0 + w;
                    } else {
                        let tab_n = ws.tabs.len().max(1);
                        let tab_w = (max_tab_strip_w / tab_n as f32).clamp(132.0, 196.0);
                        let strip_w = (tab_w * tab_n as f32).min(max_tab_strip_w);
                        let strip_rect = egui::Rect::from_min_size(
                            egui::pos2(left_x, full_rect.min.y),
                            Vec2::new(strip_w, TOP_BAR_HEIGHT),
                        );
                        strip_end_x = strip_rect.max.x;

                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(strip_rect)
                                .layout(Layout::left_to_right(Align::Center)),
                            |ui| {
                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                egui::ScrollArea::horizontal()
                                    .id_salt("topbar_tabs_scroll")
                                    .max_width(strip_w)
                                    .max_height(TOP_BAR_HEIGHT)
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                    )
                                    .show(ui, |ui| {
                                        let mut tab_rects: Vec<(usize, egui::Rect)> =
                                            Vec::with_capacity(ws.tabs.len());
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                                            for (idx, tab) in ws.tabs.iter().enumerate() {
                                                let is_active = idx == ws.active_tab;
                                                let (slot_rect, _) = ui.allocate_exact_size(
                                                    Vec2::new(tab_w, TOP_BAR_HEIGHT),
                                                    Sense::hover(),
                                                );
                                                let tab_rect = egui::Rect::from_center_size(
                                                    egui::pos2(
                                                        slot_rect.center().x,
                                                        full_rect.center().y,
                                                    ),
                                                    Vec2::new((tab_w - 4.0).max(80.0), PILL_HEIGHT),
                                                );
                                                tab_rects.push((idx, tab_rect));

                                                let tab_hovered =
                                                    hover_pos.is_some_and(|pt| tab_rect.contains(pt));
                                                let resp = ui.interact(
                                                    tab_rect,
                                                    ui.scope_id().with(("tab_item", idx)),
                                                    Sense::click_and_drag(),
                                                );
                                                let is_dragging_this = state.dragging_tab == Some(idx);

                                                if is_active {
                                                    ui.painter().rect_filled(
                                                        tab_rect,
                                                        CornerRadius::same(7),
                                                        p.surface_elevated,
                                                    );
                                                    ui.painter().rect_stroke(
                                                        tab_rect,
                                                        CornerRadius::same(7),
                                                        Stroke::new(1.0, p.border_strong),
                                                        egui::StrokeKind::Inside,
                                                    );
                                                } else if tab_hovered {
                                                    ui.painter().rect_filled(
                                                        tab_rect,
                                                        CornerRadius::same(7),
                                                        p.surface_card,
                                                    );
                                        }

                                        if is_dragging_this {
                                            ui.painter().rect_filled(
                                                tab_rect,
                                                CornerRadius::same(7),
                                                p.accent_soft,
                                            );
                                        }

                                        let active_ws_meta = input
                                            .workspace_tabs_meta
                                            .get(input.active_workspace)
                                            .map(Vec::as_slice)
                                            .unwrap_or(&[]);
                                        let meta = active_ws_meta.get(idx);
                                        let tab_kind = meta
                                            .map(|m| m.shell_kind)
                                            .unwrap_or(input.active_shell_kind);
                                        let tab_exited = meta.is_some_and(|m| m.exited);
                                        let tab_agent = meta.is_some_and(|m| m.is_agent);
                                        let tab_state = meta
                                            .map(|m| m.agent_state)
                                            .unwrap_or(AgentState::Idle);
                                        let tab_unread =
                                            meta.is_some_and(|m| m.unread_attention);
                                        let tab_can_rename =
                                            meta.is_none_or(|m| m.can_rename);
                                        let tab_has_custom =
                                            meta.is_some_and(|m| m.has_custom_title);
                                        let icon_col = if tab_exited {
                                            p.text_muted.linear_multiply(0.6)
                                        } else if is_active {
                                            shell_accent(tab_kind, &p)
                                        } else {
                                            p.text_muted
                                        };
                                        if tab_agent
                                            || tab_exited
                                            || tab_state != AgentState::Idle
                                        {
                                            draw_status_dot(
                                                &ctx,
                                                ui.painter(),
                                                egui::pos2(tab_rect.min.x + 14.0, tab_rect.center().y),
                                                tab_state,
                                                tab_unread,
                                                tab_exited,
                                                &p,
                                            );
                                        } else {
                                            icons::draw_shell_icon(
                                                ui.painter(),
                                                egui::pos2(tab_rect.min.x + 14.0, tab_rect.center().y),
                                                tab_kind,
                                                icon_col,
                                            );
                                        }

                                        let close_rect = egui::Rect::from_center_size(
                                            egui::pos2(tab_rect.max.x - 14.0, tab_rect.center().y),
                                            Vec2::splat(18.0),
                                        );
                                        let close_hovered =
                                            hover_pos.is_some_and(|pt| close_rect.contains(pt));
                                        let show_close = is_active || tab_hovered;
                                        let mut close_clicked = false;
                                        if show_close {
                                            let c_resp = ui.interact(
                                                close_rect,
                                                ui.scope_id().with(("tab_close", idx)),
                                                Sense::click(),
                                            );
                                            if close_hovered {
                                                ui.painter().rect_filled(
                                                    close_rect,
                                                    CornerRadius::same(4),
                                                    p.surface_card_hover,
                                                );
                                            }
                                            icons::draw_close(
                                                ui.painter(),
                                                close_rect.center(),
                                                if close_hovered {
                                                    p.text_primary
                                                } else {
                                                    p.text_muted
                                                },
                                                3.2,
                                            );
                                            close_clicked = c_resp.clicked();
                                        }

                                        let title_right = if show_close {
                                            close_rect.min.x - 3.0
                                        } else {
                                            tab_rect.max.x - 8.0
                                        };
                                        let title_rect = egui::Rect::from_min_max(
                                            egui::pos2(tab_rect.min.x + 26.0, tab_rect.min.y + 3.0),
                                            egui::pos2(title_right, tab_rect.max.y - 3.0),
                                        );
                                        let is_renaming = tab_can_rename
                                            && state.renaming_tab.as_ref().is_some_and(|r| {
                                                r.ws_idx == input.active_workspace
                                                    && r.tab_idx == idx
                                                    && !r.in_sidebar
                                            });
                                        let full_tab_title = {
                                            let base_title = meta
                                                .map(|m| m.display_title.as_str())
                                                .unwrap_or_else(|| tab.display_title());
                                            if tab_exited {
                                                format!("{base_title} · {}", tr.tab_exited)
                                            } else {
                                                base_title.to_string()
                                            }
                                        };
                                        if is_renaming {
                                            if let Some(ref mut r) = state.renaming_tab {
                                                match draw_inline_rename(
                                                    ui,
                                                    title_rect,
                                                    &mut r.buf,
                                                    &mut r.focus_pending,
                                                ) {
                                                    InlineRenameResult::Commit => {
                                                        actions.push(
                                                            UiAction::RenameTabInWorkspace {
                                                                ws_idx: input.active_workspace,
                                                                tab_idx: idx,
                                                                title: resolve_tab_rename(&r.buf),
                                                            },
                                                        );
                                                        state.renaming_tab = None;
                                                    }
                                                    InlineRenameResult::Cancel => {
                                                        state.renaming_tab = None;
                                                    }
                                                    InlineRenameResult::Editing => {}
                                                }
                                            }
                                        } else {
                                            let t_font = egui::FontId::proportional(12.2);
                                            let max_w = (title_right - title_rect.min.x).max(20.0);
                                            let clipped = truncate_to_width(
                                                ui.painter(),
                                                &full_tab_title,
                                                t_font.clone(),
                                                max_w,
                                            );
                                            ui.painter().text(
                                                egui::pos2(title_rect.min.x, tab_rect.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                clipped,
                                                t_font,
                                                if tab_exited {
                                                    p.text_muted.linear_multiply(0.8)
                                                } else if is_active {
                                                    p.text_primary
                                                } else {
                                                    p.text_secondary
                                                },
                                            );
                                        }

                                        if !is_renaming && !close_hovered && resp.drag_started() {
                                            state.dragging_tab = Some(idx);
                                        }

                                        if close_clicked || resp.middle_clicked() {
                                            actions.push(UiAction::CloseTab(idx));
                                        } else if resp.double_clicked()
                                            && !is_renaming
                                            && tab_can_rename
                                        {
                                            state.renaming_tab = Some(RenameTabState {
                                                ws_idx: input.active_workspace,
                                                tab_idx: idx,
                                                buf: tab.display_title().to_string(),
                                                in_sidebar: false,
                                                focus_pending: true,
                                            });
                                        } else if resp.clicked() && !is_renaming {
                                            actions.push(UiAction::SelectTab(idx));
                                        }

                                        let resp = if !is_renaming && state.dragging_tab.is_none() {
                                            resp.on_hover_text(&full_tab_title)
                                        } else {
                                            resp
                                        };

                                        let tab_title_owned = meta
                                            .map(|m| m.display_title.as_str())
                                            .unwrap_or_else(|| tab.display_title())
                                            .to_string();
                                        resp.context_menu(|ui| {
                                            show_tab_context_menu(
                                                ui,
                                                input.active_workspace,
                                                idx,
                                                ws.tabs.len(),
                                                &tab_title_owned,
                                                tab_can_rename,
                                                tab_has_custom,
                                                false,
                                                tr,
                                                state,
                                                &mut actions,
                                            );
                                        });
                                    }
                                });

                                // Drag-to-reorder drop indicator and commit on pointer release.
                                if let Some(from_idx) = state.dragging_tab {
                                    if let Some(dp) = drag_pos {
                                        let mut insert_pos = tab_rects.len();
                                        for (pos_i, &(_, r)) in tab_rects.iter().enumerate() {
                                            if dp.x < r.center().x {
                                                insert_pos = pos_i;
                                                break;
                                            }
                                        }
                                        let bar_x = if let Some(&(_, r)) = tab_rects.get(insert_pos)
                                        {
                                            r.min.x - 1.0
                                        } else if let Some(&(_, r)) = tab_rects.last() {
                                            r.max.x + 1.0
                                        } else {
                                            0.0
                                        };
                                        if !tab_rects.is_empty() {
                                            let top = tab_rects[0].1.min.y + 3.0;
                                            let bot = tab_rects[0].1.max.y - 3.0;
                                            ui.painter().line_segment(
                                                [
                                                    egui::pos2(bar_x, top),
                                                    egui::pos2(bar_x, bot),
                                                ],
                                                Stroke::new(2.0, p.accent),
                                            );
                                        }
                                        if !ui.input(|i| i.pointer.primary_down()) {
                                            let to_idx = if insert_pos > from_idx {
                                                insert_pos - 1
                                            } else {
                                                insert_pos
                                            };
                                            if to_idx != from_idx && to_idx < tab_rects.len() {
                                                actions.push(UiAction::MoveTab {
                                                    from: from_idx,
                                                    to: to_idx,
                                                });
                                            }
                                            state.dragging_tab = None;
                                        }
                                    } else if !ui.input(|i| i.pointer.primary_down()) {
                                        state.dragging_tab = None;
                                    }
                                }
                            });
                    },
                );
                    }
                }

                // Connected `[ + | ▾ ]` split-pill button vertically centered with tabs
                let split_pill_x = strip_end_x + 4.0;
                let split_pill_rect = egui::Rect::from_min_size(
                    egui::pos2(split_pill_x, full_rect.center().y - PILL_HEIGHT * 0.5),
                    Vec2::new(48.0, PILL_HEIGHT),
                );
                let plus_rect = egui::Rect::from_min_max(
                    split_pill_rect.min,
                    egui::pos2(split_pill_rect.min.x + 28.0, split_pill_rect.max.y),
                );
                let drop_rect = egui::Rect::from_min_max(
                    egui::pos2(split_pill_rect.min.x + 28.0, split_pill_rect.min.y),
                    split_pill_rect.max,
                );
                let plus_hov = hover_pos.is_some_and(|pt| plus_rect.contains(pt));
                let drop_hov = hover_pos.is_some_and(|pt| drop_rect.contains(pt));

                let plus_resp =
                    ui.interact(plus_rect, Id::unique("topbar_new_tab_plus"), Sense::click());
                let drop_id = Id::unique("topbar_shell_dropdown");
                let drop_resp = ui.interact(drop_rect, drop_id, Sense::click());

                if plus_hov {
                    ui.painter().rect_filled(
                        plus_rect,
                        CornerRadius {
                            nw: 7,
                            ne: 0,
                            sw: 7,
                            se: 0,
                        },
                        p.surface_card_hover,
                    );
                }
                if drop_hov {
                    ui.painter().rect_filled(
                        drop_rect,
                        CornerRadius {
                            nw: 0,
                            ne: 7,
                            sw: 0,
                            se: 7,
                        },
                        p.surface_card_hover,
                    );
                }
                if plus_hov || drop_hov {
                    ui.painter().rect_stroke(
                        split_pill_rect,
                        CornerRadius::same(7),
                        Stroke::new(1.0, p.border_subtle),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().line_segment(
                        [
                            egui::pos2(plus_rect.max.x, plus_rect.min.y + 6.0),
                            egui::pos2(plus_rect.max.x, plus_rect.max.y - 6.0),
                        ],
                        Stroke::new(1.0, p.border_subtle),
                    );
                }
                icons::draw_plus(
                    ui.painter(),
                    plus_rect.center(),
                    if plus_hov { p.text_primary } else { p.text_secondary },
                    4.2,
                );
                icons::draw_chevron_down(
                    ui.painter(),
                    drop_rect.center(),
                    if drop_hov { p.text_primary } else { p.text_muted },
                );
                if plus_resp.on_hover_text(tr.topbar_new_tab_tooltip).clicked() {
                    actions.push(UiAction::NewTab(None));
                }
                egui::Popup::menu(&drop_resp)
                    .id(drop_id.with("popup"))
                    .show(|ui| {
                        ui.set_min_width(200.0);
                        ui.label(RichText::new(tr.profiles).size(10.0).strong().color(p.text_muted));
                        ui.add_space(2.0);
                        for shell in input.shells {
                            let col = shell_accent(shell.kind, &p);
                            let (r, resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width().max(180.0), 26.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter()
                                    .rect_filled(r, CornerRadius::same(6), p.surface_card_hover);
                            }
                            icons::draw_shell_icon(
                                ui.painter(),
                                egui::pos2(r.min.x + 12.0, r.center().y),
                                shell.kind,
                                col,
                            );
                            ui.painter().text(
                                egui::pos2(r.min.x + 28.0, r.center().y),
                                egui::Align2::LEFT_CENTER,
                                &shell.name,
                                egui::FontId::proportional(12.2),
                                p.text_primary,
                            );
                            if resp.on_hover_text(&shell.program).clicked() {
                                actions.push(UiAction::NewTab(Some(shell.id.clone())));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button(tr.menu_command_palette).clicked() {
                            actions.push(UiAction::OpenPalette);
                            ui.close();
                        }
                        if ui.button(tr.menu_settings).clicked() {
                            actions.push(UiAction::ToggleSettings);
                            ui.close();
                        }
                    });
                drag_start = split_pill_rect.max.x + 6.0;
            }

            // Optional CWD copy badge (unused in ultra-minimal context header)
            let _ = (&cwd_label, cwd_pill_w);
            if show_cwd_pill {
                let cwd_rect = egui::Rect::from_min_size(
                    egui::pos2(
                        right_limit - cwd_pill_w,
                        full_rect.center().y - 12.0,
                    ),
                    Vec2::new(cwd_pill_w, 24.0),
                );
                right_limit = cwd_rect.min.x - 8.0;
                let cwd_hov = hover_pos.is_some_and(|pt| cwd_rect.contains(pt));
                let cwd_resp = ui.interact(cwd_rect, Id::unique("topbar_cwd_pill"), Sense::click());
                ui.painter().rect_filled(
                    cwd_rect,
                    CornerRadius::same(6),
                    if cwd_hov {
                        p.surface_card_hover
                    } else {
                        p.surface_card
                    },
                );
                ui.painter().rect_stroke(
                    cwd_rect,
                    CornerRadius::same(6),
                    Stroke::new(
                        1.0,
                        if cwd_hov {
                            p.border_strong
                        } else {
                            p.border_subtle
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                icons::draw_folder(
                    ui.painter(),
                    egui::pos2(cwd_rect.min.x + 12.0, cwd_rect.center().y),
                    if cwd_hov { p.accent } else { p.text_muted },
                );
                ui.painter().text(
                    egui::pos2(cwd_rect.min.x + 24.0, cwd_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &cwd_label,
                    egui::FontId::proportional(11.0),
                    if cwd_hov {
                        p.text_primary
                    } else {
                        p.text_muted
                    },
                );
                if cwd_resp
                    .on_hover_text(format!("{}\nClick to copy path", input.active_cwd))
                    .clicked()
                {
                    actions.push(UiAction::CopyCwd);
                }
            }

            // Draggable spacer in topbar
            if right_limit > drag_start {
                let drag_rect = egui::Rect::from_min_max(
                    egui::pos2(drag_start, full_rect.min.y),
                    egui::pos2(right_limit, full_rect.max.y),
                );
                let drag_resp = ui.interact(
                    drag_rect,
                    Id::unique("topbar_drag_area"),
                    Sense::click_and_drag(),
                );
                if drag_resp.double_clicked() {
                    actions.push(UiAction::WindowToggleMaximize);
                } else if drag_resp.drag_started() {
                    actions.push(UiAction::WindowDrag);
                }
            }

            // Caption buttons render
            let min_hov = hover_pos.is_some_and(|pt| min_btn.contains(pt));
            let min_resp = ui.interact(min_btn, Id::unique("caption_min"), Sense::click());
            if min_hov {
                ui.painter().rect_filled(min_btn, 0.0, p.surface_card_hover);
            }
            icons::draw_minimize(
                ui.painter(),
                min_btn.center(),
                if min_hov {
                    p.text_primary
                } else {
                    p.text_secondary
                },
            );
            if min_resp.on_hover_text("Minimize").clicked() {
                actions.push(UiAction::WindowMinimize);
            }

            let max_hov = hover_pos.is_some_and(|pt| max_btn.contains(pt));
            let max_resp = ui.interact(max_btn, Id::unique("caption_max"), Sense::click());
            if max_hov {
                ui.painter().rect_filled(max_btn, 0.0, p.surface_card_hover);
            }
            if input.maximized {
                icons::draw_restore(
                    ui.painter(),
                    max_btn.center(),
                    if max_hov {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                );
            } else {
                icons::draw_maximize(
                    ui.painter(),
                    max_btn.center(),
                    if max_hov {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                );
            }
            if max_resp.on_hover_text("Maximize / Restore").clicked() {
                actions.push(UiAction::WindowToggleMaximize);
            }

            let close_hov = hover_pos.is_some_and(|pt| close_btn.contains(pt));
            let close_resp = ui.interact(close_btn, Id::unique("caption_close"), Sense::click());
            if close_hov {
                ui.painter().rect_filled(close_btn, 0.0, p.close_hover_red);
            }
            icons::draw_close(
                ui.painter(),
                close_btn.center(),
                if close_hov {
                    Color32::WHITE
                } else {
                    p.text_secondary
                },
                4.3,
            );
            if close_resp.on_hover_text("Close").clicked() {
                actions.push(UiAction::WindowClose);
            }
        });

    // ─── 3. Central Transparent Terminal Viewport (NO Bottom Status Bar!) ────
    // Leave root_ui's remaining rect unconsumed so egui_wants_pointer_input() stays false over the terminal.
    let central = ui.available_rect_before_wrap();

    // ─── 3.5 Dormant Workspace Empty-State Guide ─────────────────────────────
    if !state.any_modal_open() {
        if let Some(ws) = input.workspaces.get(input.active_workspace) {
            let pending_count = input
                .pending_workspace_tabs
                .get(input.active_workspace)
                .copied()
                .unwrap_or(0);
            if ws.tabs.is_empty() && pending_count == 0 {
                let ws_idx = input.active_workspace;
                let has_template = !ws.launch_template.is_empty();
                let center_pos = central.center();
                egui::Area::new(Id::unique("dormant_ws_guide"))
                    .order(egui::Order::Background)
                    .pivot(egui::Align2::CENTER_CENTER)
                    .fixed_pos(center_pos)
                    .show(&ctx, |ui| {
                        Frame::NONE
                            .fill(p.surface_card)
                            .stroke(Stroke::new(1.0, p.border_subtle))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(28, 24))
                            .show(ui, |ui| {
                                ui.set_max_width(440.0);
                                ui.vertical_centered(|ui| {
                                    let (ic_r, _) =
                                        ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                                    ui.painter().rect_filled(
                                        ic_r,
                                        CornerRadius::same(10),
                                        p.accent_soft,
                                    );
                                    icons::draw_power_off(
                                        ui.painter(),
                                        ic_r.center(),
                                        p.accent,
                                    );
                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new(&ws.name)
                                            .size(18.0)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(truncate_path(
                                            &ws.root_dir.to_string_lossy(),
                                            52,
                                        ))
                                        .size(11.5)
                                        .monospace()
                                        .color(p.text_muted),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(tr.dormant_subtitle)
                                            .size(12.2)
                                            .color(p.text_secondary),
                                    );
                                    if !ws.profile.is_empty() {
                                        ui.add_space(10.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                            if let Some(ref sh) = ws.profile.default_shell {
                                                draw_keycap(
                                                    ui,
                                                    &format!("{}: {sh}", tr.dormant_profile_shell),
                                                    &p,
                                                );
                                            }
                                            if !ws.profile.env.is_empty() {
                                                draw_keycap(
                                                    ui,
                                                    &format!(
                                                        "{} {}",
                                                        ws.profile.env.len(),
                                                        tr.dormant_profile_env_suffix
                                                    ),
                                                    &p,
                                                );
                                            }
                                            if let Some(ref init) = ws.profile.init_command {
                                                draw_keycap(
                                                    ui,
                                                    &format!(
                                                        "{}: {}",
                                                        tr.dormant_profile_init,
                                                        truncate_label(init, 22)
                                                    ),
                                                    &p,
                                                );
                                            }
                                        });
                                    }
                                    ui.add_space(16.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        if has_template {
                                            let lbl = i18n::dormant_launch_template_label(
                                                input.locale,
                                                ws.launch_template.len(),
                                            );
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(lbl).color(Color32::WHITE),
                                                    )
                                                    .fill(p.accent)
                                                    .stroke(Stroke::NONE)
                                                    .min_size(Vec2::new(136.0, 32.0)),
                                                )
                                                .clicked()
                                            {
                                                actions.push(UiAction::LaunchWorkspaceTemplate(
                                                    ws_idx,
                                                ));
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(tr.dormant_new_terminal)
                                                        .min_size(Vec2::new(108.0, 32.0)),
                                                )
                                                .clicked()
                                            {
                                                actions.push(UiAction::NewTabInWorkspace {
                                                    ws_idx,
                                                    shell_id: None,
                                                });
                                            }
                                        } else if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(tr.dormant_new_terminal)
                                                        .color(Color32::WHITE),
                                                )
                                                .fill(p.accent)
                                                .stroke(Stroke::NONE)
                                                .min_size(Vec2::new(124.0, 32.0)),
                                            )
                                            .clicked()
                                        {
                                            actions.push(UiAction::NewTabInWorkspace {
                                                ws_idx,
                                                shell_id: None,
                                            });
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(tr.dormant_edit_workspace)
                                                    .min_size(Vec2::new(112.0, 32.0)),
                                            )
                                            .clicked()
                                        {
                                            actions.push(UiAction::OpenEditWorkspace(ws_idx));
                                        }
                                    });
                                    if !has_template && ws.profile.is_empty() {
                                        ui.add_space(10.0);
                                        ui.label(
                                            RichText::new(tr.dormant_no_template_hint)
                                                .size(10.8)
                                                .color(p.text_muted),
                                        );
                                    }
                                });
                            });
                    });
            }
        }
    }

    // ─── 4. Non-Intrusive Floating Capsules inside Terminal Viewport ─────────
    let zoom_pct = (input.font_size / input.base_font_size.max(1.0) * 100.0).round();
    let show_zoom_pill = (zoom_pct - 100.0).abs() >= 1.0;
    if input.active_display_offset > 0 || show_zoom_pill {
        egui::Area::new(Id::unique("floating_bottom_right_pills"))
            .order(egui::Order::Tooltip)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(egui::pos2(central.max.x - 16.0, central.max.y - 14.0))
            .show(&ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if show_zoom_pill {
                        let resp = Frame::NONE
                            .fill(p.overlay_bg)
                            .stroke(Stroke::new(1.0, p.border_strong))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(10, 5))
                            .shadow(egui::Shadow {
                                offset: [0, 3],
                                blur: 10,
                                spread: 0,
                                color: Color32::from_black_alpha(95),
                            })
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{zoom_pct:.0}% · {}",
                                        tr.zoom_reset_suffix
                                    ))
                                    .size(11.0)
                                    .color(p.text_secondary),
                                );
                            })
                            .response;
                        let click = ui.interact(
                            resp.rect,
                            Id::unique("zoom_reset_pill"),
                            Sense::click(),
                        );
                        if click.on_hover_text("Reset zoom (Ctrl+0)").clicked() {
                            actions.push(UiAction::ZoomReset);
                        }
                    }

                    if input.active_display_offset > 0 {
                        let resp = Frame::NONE
                            .fill(p.overlay_bg)
                            .stroke(Stroke::new(1.0, p.accent.linear_multiply(0.65)))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(11, 5))
                            .shadow(egui::Shadow {
                                offset: [0, 3],
                                blur: 10,
                                spread: 0,
                                color: Color32::from_black_alpha(110),
                            })
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (ar, _) = ui.allocate_exact_size(
                                        Vec2::splat(12.0),
                                        Sense::hover(),
                                    );
                                    icons::draw_arrow_down(ui.painter(), ar.center(), p.accent);
                                    ui.label(
                                        RichText::new(i18n::scroll_bottom_label(
                                            input.locale,
                                            input.active_display_offset,
                                        ))
                                        .size(11.0)
                                        .color(p.text_primary),
                                    );
                                });
                            })
                            .response;
                        let click = ui.interact(
                            resp.rect,
                            Id::unique("scroll_bottom_pill"),
                            Sense::click(),
                        );
                        if click.clicked() {
                            actions.push(UiAction::JumpToBottom);
                        }
                    }
                });
            });
    }

    // Transient bottom-center Toast pill
    if let Some((msg, at)) = state.status_toast.clone() {
        if at.elapsed().as_millis() < 2600 {
            let dot_col = if state.status_toast_is_error {
                p.toast_err
            } else {
                p.toast_fg
            };
            egui::Area::new(Id::unique("floating_toast_pill"))
                .order(egui::Order::Tooltip)
                .pivot(egui::Align2::CENTER_BOTTOM)
                .fixed_pos(egui::pos2(central.center().x, central.max.y - 16.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    Frame::NONE
                        .fill(p.overlay_bg)
                        .stroke(Stroke::new(1.0, p.border_strong))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(14, 6))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 14,
                            spread: 0,
                            color: Color32::from_black_alpha(120),
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                let (dr, _) =
                                    ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                ui.painter().circle_filled(dr.center(), 3.2, dot_col);
                                ui.label(
                                    RichText::new(msg)
                                        .size(11.8)
                                        .color(p.text_primary),
                                );
                            });
                        });
                });
        } else {
            state.status_toast = None;
        }
    }

    // Transient Resize HUD (Cols × Rows)
    if let Some((cols, rows, at)) = state.resize_hud {
        if at.elapsed().as_millis() < 900 {
            egui::Area::new(Id::unique("resize_hud"))
                .order(egui::Order::Tooltip)
                .pivot(egui::Align2::CENTER_CENTER)
                .fixed_pos(central.center())
                .interactable(false)
                .show(&ctx, |ui| {
                    Frame::NONE
                        .fill(p.overlay_bg)
                        .stroke(Stroke::new(1.0, p.border_strong))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::symmetric(16, 8))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 16,
                            spread: 0,
                            color: Color32::from_black_alpha(120),
                        })
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{cols} × {rows}"))
                                    .font(egui::FontId::monospace(14.0))
                                    .strong()
                                    .color(p.text_primary),
                            );
                        });
                });
        } else {
            state.resize_hud = None;
        }
    }

    // Transient Zoom HUD
    if let Some((size, base, at)) = state.zoom_hud {
        if at.elapsed().as_millis() < 1200 {
            let pct = (size / base.max(1.0) * 100.0).round();
            egui::Area::new(Id::unique("zoom_hud"))
                .order(egui::Order::Tooltip)
                .pivot(egui::Align2::CENTER_CENTER)
                .fixed_pos(central.center())
                .interactable(false)
                .show(&ctx, |ui| {
                    Frame::NONE
                        .fill(p.overlay_bg)
                        .stroke(Stroke::new(1.0, p.border_strong))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::symmetric(16, 8))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 16,
                            spread: 0,
                            color: Color32::from_black_alpha(120),
                        })
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{size:.0}px · {pct:.0}%"))
                                    .font(egui::FontId::monospace(14.0))
                                    .strong()
                                    .color(p.text_primary),
                            );
                        });
                });
        } else {
            state.zoom_hud = None;
        }
    }

    // ─── 5. Floating Find Bar (`Ctrl+Shift+F`) ──────────────────────────────
    if state.show_find {
        egui::Area::new(Id::unique("find_overlay"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(egui::pos2(central.max.x - 16.0, central.min.y + 12.0))
            .show(&ctx, |ui| {
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border_strong))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 7))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 20,
                        spread: 0,
                        color: Color32::from_black_alpha(130),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (sr, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            icons::draw_search(ui.painter(), sr.center(), p.text_muted);

                            let te = ui.add(
                                egui::TextEdit::singleline(&mut state.find_query)
                                    .hint_text(tr.find_placeholder)
                                    .frame(egui::Frame::NONE)
                                    .desired_width(185.0),
                            );
                            if state.find_focus_pending {
                                te.request_focus();
                                state.find_focus_pending = false;
                            }
                            if te.changed() {
                                actions.push(UiAction::SearchQueryChanged {
                                    query: state.find_query.clone(),
                                    case_sensitive: state.find_case_sensitive,
                                });
                            }
                            if te.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                if ui.input(|i| i.modifiers.shift) {
                                    actions.push(UiAction::SearchPrev);
                                } else {
                                    actions.push(UiAction::SearchNext);
                                }
                            }
                            if ui.input(|i| i.key_pressed(Key::Escape)) {
                                actions.push(UiAction::CloseFind);
                            }

                            let count_txt = if state.find_query.is_empty() {
                                String::new()
                            } else if state.find_match_count == 0 {
                                "0/0".into()
                            } else {
                                format!(
                                    "{}/{}",
                                    state.find_active_idx.unwrap_or(0) + 1,
                                    state.find_match_count
                                )
                            };
                            if !count_txt.is_empty() {
                                ui.label(
                                    RichText::new(count_txt)
                                        .font(egui::FontId::monospace(10.8))
                                        .color(p.text_muted),
                                );
                            }

                            let aa_btn = egui::Button::new(
                                RichText::new("Aa")
                                    .size(11.0)
                                    .strong()
                                    .color(if state.find_case_sensitive {
                                        Color32::WHITE
                                    } else {
                                        p.text_muted
                                    }),
                            )
                            .fill(if state.find_case_sensitive {
                                p.accent
                            } else {
                                p.surface_card
                            })
                            .stroke(Stroke::new(1.0, p.border_subtle))
                            .corner_radius(CornerRadius::same(5));
                            if ui.add(aa_btn).on_hover_text("Match case").clicked() {
                                state.find_case_sensitive = !state.find_case_sensitive;
                                actions.push(UiAction::SearchQueryChanged {
                                    query: state.find_query.clone(),
                                    case_sensitive: state.find_case_sensitive,
                                });
                            }

                            if icon_button(
                                ui,
                                "Previous (Shift+Enter)",
                                &p,
                                icons::draw_chevron_up,
                            ) {
                                actions.push(UiAction::SearchPrev);
                            }
                            if icon_button(ui, "Next (Enter)", &p, icons::draw_chevron_down) {
                                actions.push(UiAction::SearchNext);
                            }
                            let (cr, cresp) =
                                ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                            if cresp.hovered() {
                                ui.painter()
                                    .rect_filled(cr, CornerRadius::same(5), p.surface_card_hover);
                            }
                            icons::draw_close(ui.painter(), cr.center(), p.text_muted, 3.4);
                            if cresp.clicked() {
                                actions.push(UiAction::CloseFind);
                            }
                        });
                    });
            });
    }

    // ─── 6. Centered Settings Modal (`Ctrl+,`) ───────────────────────────────
    if state.show_settings {
        if draw_modal_scrim(&ctx, "settings_scrim", &p)
            || ui.input(|i| i.key_pressed(Key::Escape))
        {
            actions.push(UiAction::ToggleSettings);
        }

        egui::Area::new(Id::unique("settings_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border_strong))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::ZERO)
                    .shadow(egui::Shadow {
                        offset: [0, 16],
                        blur: 44,
                        spread: 0,
                        color: Color32::from_black_alpha(175),
                    })
                    .show(ui, |ui| {
                        let modal_w = 660.0;
                        let modal_h = 586.0;
                        ui.set_width(modal_w);
                        ui.set_height(modal_h);

                        // Header bar
                        let (hdr_r, _) =
                            ui.allocate_exact_size(Vec2::new(modal_w, 48.0), Sense::hover());
                        ui.painter().line_segment(
                            [
                                egui::pos2(hdr_r.min.x, hdr_r.max.y - 0.5),
                                egui::pos2(hdr_r.max.x, hdr_r.max.y - 0.5),
                            ],
                            Stroke::new(1.0, p.border_subtle),
                        );
                        ui.painter().text(
                            egui::pos2(hdr_r.min.x + 20.0, hdr_r.center().y),
                            egui::Align2::LEFT_CENTER,
                            tr.settings_title,
                            egui::FontId::proportional(15.0),
                            p.text_primary,
                        );
                        let close_r = egui::Rect::from_center_size(
                            egui::pos2(hdr_r.max.x - 24.0, hdr_r.center().y),
                            Vec2::splat(26.0),
                        );
                        let c_resp =
                            ui.interact(close_r, Id::unique("settings_close"), Sense::click());
                        if c_resp.hovered() {
                            ui.painter().rect_filled(
                                close_r,
                                CornerRadius::same(6),
                                p.surface_card_hover,
                            );
                        }
                        icons::draw_close(
                            ui.painter(),
                            close_r.center(),
                            if c_resp.hovered() {
                                p.text_primary
                            } else {
                                p.text_muted
                            },
                            4.0,
                        );
                        if c_resp.clicked() {
                            actions.push(UiAction::ToggleSettings);
                        }

                        // Middle 2-column body
                        let footer_h = 52.0;
                        let body_h = modal_h - 48.0 - footer_h;
                        let body_rect = egui::Rect::from_min_size(
                            egui::pos2(hdr_r.min.x, hdr_r.max.y),
                            Vec2::new(modal_w, body_h),
                        );
                        let nav_w = 158.0;
                        let nav_rect = egui::Rect::from_min_size(
                            body_rect.min,
                            Vec2::new(nav_w, body_h),
                        );
                        let content_rect = egui::Rect::from_min_max(
                            egui::pos2(nav_rect.max.x, body_rect.min.y),
                            body_rect.max,
                        );
                        ui.painter().line_segment(
                            [
                                egui::pos2(nav_rect.max.x - 0.5, body_rect.min.y),
                                egui::pos2(nav_rect.max.x - 0.5, body_rect.max.y),
                            ],
                            Stroke::new(1.0, p.border_subtle),
                        );

                        // Left Nav
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(nav_rect.shrink2(Vec2::new(10.0, 12.0)))
                                .layout(Layout::top_down(Align::Min)),
                            |ui| {
                                for (tab_val, label, draw_fn) in [
                                    (
                                        SettingsTab::Appearance,
                                        tr.settings_nav_appearance,
                                        icons::draw_appearance as fn(&egui::Painter, egui::Pos2, Color32),
                                    ),
                                    (
                                        SettingsTab::Typography,
                                        tr.settings_nav_typography,
                                        icons::draw_typography as fn(&egui::Painter, egui::Pos2, Color32),
                                    ),
                                    (
                                        SettingsTab::Behavior,
                                        tr.settings_nav_behavior,
                                        icons::draw_sliders as fn(&egui::Painter, egui::Pos2, Color32),
                                    ),
                                ] {
                                    let active = state.settings_tab == tab_val;
                                    let (rr, rresp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 32.0),
                                        Sense::click(),
                                    );
                                    if active {
                                        ui.painter().rect_filled(
                                            rr,
                                            CornerRadius::same(7),
                                            p.accent_soft,
                                        );
                                    } else if rresp.hovered() {
                                        ui.painter().rect_filled(
                                            rr,
                                            CornerRadius::same(7),
                                            p.surface_card,
                                        );
                                    }
                                    draw_fn(
                                        ui.painter(),
                                        egui::pos2(rr.min.x + 15.0, rr.center().y),
                                        if active { p.accent } else { p.text_muted },
                                    );
                                    ui.painter().text(
                                        egui::pos2(rr.min.x + 32.0, rr.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        label,
                                        egui::FontId::proportional(12.5),
                                        if active {
                                            p.text_primary
                                        } else {
                                            p.text_secondary
                                        },
                                    );
                                    if rresp.clicked() {
                                        state.settings_tab = tab_val;
                                    }
                                    ui.add_space(3.0);
                                }
                            },
                        );

                        // Right Content
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(content_rect.shrink2(Vec2::new(22.0, 16.0)))
                                .layout(Layout::top_down(Align::Min)),
                            |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("settings_content_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| match state.settings_tab {
                                        SettingsTab::Appearance => {
                                            ui.label(
                                                RichText::new(tr.settings_theme)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.add_space(8.0);
                                            egui::Grid::new("settings_theme_grid")
                                                .num_columns(3)
                                                .spacing(Vec2::new(10.0, 10.0))
                                                .show(ui, |ui| {
                                                    for (i, preset) in
                                                        ThemeConfig::builtin_themes()
                                                            .iter()
                                                            .enumerate()
                                                    {
                                                        let selected = preset
                                                            .name
                                                            .eq_ignore_ascii_case(
                                                                &input.theme.name,
                                                            );
                                                        let bg = {
                                                            let c = preset.background_rgb();
                                                            Color32::from_rgb(c[0], c[1], c[2])
                                                        };
                                                        let fg = {
                                                            let c = preset.foreground_rgb();
                                                            Color32::from_rgb(c[0], c[1], c[2])
                                                        };
                                                        let blue = {
                                                            let c = preset.ansi_rgb(4);
                                                            Color32::from_rgb(c[0], c[1], c[2])
                                                        };
                                                        let green = {
                                                            let c = preset.ansi_rgb(2);
                                                            Color32::from_rgb(c[0], c[1], c[2])
                                                        };
                                                        let (sw, sw_resp) =
                                                            ui.allocate_exact_size(
                                                                Vec2::new(142.0, 60.0),
                                                                Sense::click(),
                                                            );
                                                        ui.painter().rect_filled(
                                                            sw,
                                                            CornerRadius::same(9),
                                                            bg,
                                                        );
                                                        ui.painter().rect_stroke(
                                                            sw,
                                                            CornerRadius::same(9),
                                                            Stroke::new(
                                                                if selected { 1.8 } else { 1.0 },
                                                                if selected {
                                                                    p.accent
                                                                } else {
                                                                    p.border_subtle
                                                                },
                                                            ),
                                                            egui::StrokeKind::Inside,
                                                        );
                                                        ui.painter().text(
                                                            egui::pos2(
                                                                sw.min.x + 10.0,
                                                                sw.min.y + 18.0,
                                                            ),
                                                            egui::Align2::LEFT_CENTER,
                                                            "PS >_",
                                                            egui::FontId::monospace(11.0),
                                                            blue,
                                                        );
                                                        ui.painter().text(
                                                            egui::pos2(
                                                                sw.min.x + 52.0,
                                                                sw.min.y + 18.0,
                                                            ),
                                                            egui::Align2::LEFT_CENTER,
                                                            "ok",
                                                            egui::FontId::monospace(11.0),
                                                            green,
                                                        );
                                                        ui.painter().text(
                                                            egui::pos2(
                                                                sw.min.x + 10.0,
                                                                sw.max.y - 14.0,
                                                            ),
                                                            egui::Align2::LEFT_CENTER,
                                                            truncate_label(&preset.name, 18),
                                                            egui::FontId::proportional(11.0),
                                                            fg,
                                                        );
                                                        if selected {
                                                            let badge = egui::Rect::from_center_size(
                                                                egui::pos2(
                                                                    sw.max.x - 14.0,
                                                                    sw.min.y + 14.0,
                                                                ),
                                                                Vec2::splat(16.0),
                                                            );
                                                            ui.painter().circle_filled(
                                                                badge.center(),
                                                                7.5,
                                                                p.accent,
                                                            );
                                                            icons::draw_check(
                                                                ui.painter(),
                                                                badge.center(),
                                                                Color32::WHITE,
                                                            );
                                                        }
                                                        if sw_resp.clicked() {
                                                            actions.push(UiAction::ApplyTheme(
                                                                preset.name.clone(),
                                                            ));
                                                        }
                                                        if i % 3 == 2 {
                                                            ui.end_row();
                                                        }
                                                    }
                                                });

                                            ui.add_space(14.0);
                                            ui.label(
                                                RichText::new(tr.settings_backdrop)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.add_space(6.0);
                                            if let Some(next_bd) = linear_segmented(
                                                ui,
                                                "backdrop_seg",
                                                input.backdrop,
                                                &[
                                                    (BackdropMode::MicaAlt, "Mica Alt"),
                                                    (BackdropMode::Mica, "Mica"),
                                                    (BackdropMode::Acrylic, "Acrylic"),
                                                    (BackdropMode::None, tr.backdrop_solid),
                                                ],
                                                &p,
                                            ) {
                                                // Step cycle to reach chosen backdrop cleanly.
                                                let mut cur = input.backdrop;
                                                for _ in 0..4 {
                                                    if cur == next_bd {
                                                        break;
                                                    }
                                                    cur = cur.next();
                                                    actions.push(UiAction::CycleBackdrop);
                                                }
                                            }

                                            ui.add_space(14.0);
                                            let mut op = input.background_opacity;
                                            let op_label = format!("{:.0}%", op * 100.0);
                                            if linear_slider(
                                                ui,
                                                "opacity_slider",
                                                &mut op,
                                                0.60..=1.0,
                                                tr.settings_opacity,
                                                op_label,
                                                &p,
                                            ) {
                                                actions.push(UiAction::UpdateBackgroundOpacity(op));
                                            }

                                            ui.add_space(8.0);
                                            let mut px = input.padding_x;
                                            let px_label = format!("{px:.0} px");
                                            if linear_slider(
                                                ui,
                                                "pad_x_slider",
                                                &mut px,
                                                0.0..=36.0,
                                                tr.settings_pad_x,
                                                px_label,
                                                &p,
                                            ) {
                                                actions.push(UiAction::UpdatePadding {
                                                    x: px.round(),
                                                    y: input.padding_y,
                                                });
                                            }

                                            ui.add_space(8.0);
                                            let mut py = input.padding_y;
                                            let py_label = format!("{py:.0} px");
                                            if linear_slider(
                                                ui,
                                                "pad_y_slider",
                                                &mut py,
                                                0.0..=32.0,
                                                tr.settings_pad_y,
                                                py_label,
                                                &p,
                                            ) {
                                                actions.push(UiAction::UpdatePadding {
                                                    x: input.padding_x,
                                                    y: py.round(),
                                                });
                                            }
                                        }
                                        SettingsTab::Typography => {
                                            ui.label(
                                                RichText::new(tr.settings_font_family)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.add_space(6.0);
                                            let mut selected_font = input.font_family.to_string();
                                            egui::ComboBox::from_id_salt("settings_font_family")
                                                .selected_text(&selected_font)
                                                .width(ui.available_width())
                                                .show_ui(ui, |ui| {
                                                    for name in input.available_mono_fonts {
                                                        if ui
                                                            .selectable_value(
                                                                &mut selected_font,
                                                                name.clone(),
                                                                name,
                                                            )
                                                            .changed()
                                                        {
                                                            actions.push(
                                                                UiAction::UpdateFontFamily(
                                                                    name.clone(),
                                                                ),
                                                            );
                                                        }
                                                    }
                                                });

                                            ui.add_space(16.0);
                                            let mut fsize = input.font_size;
                                            let fsize_label = format!("{fsize:.0} px");
                                            if linear_slider(
                                                ui,
                                                "font_size_slider",
                                                &mut fsize,
                                                10.0..=28.0,
                                                tr.settings_font_size,
                                                fsize_label,
                                                &p,
                                            ) {
                                                actions.push(UiAction::UpdateFontSize(
                                                    fsize.round(),
                                                ));
                                            }

                                            ui.add_space(12.0);
                                            let mut lh = input.line_height;
                                            let lh_label = format!("{lh:.2}×");
                                            if linear_slider(
                                                ui,
                                                "line_height_slider",
                                                &mut lh,
                                                1.0..=1.6,
                                                tr.settings_line_height,
                                                lh_label,
                                                &p,
                                            ) {
                                                actions.push(UiAction::UpdateLineHeight(lh));
                                            }

                                            ui.add_space(20.0);
                                            ui.label(
                                                RichText::new(tr.settings_preview)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.add_space(6.0);
                                            let tbg = input.theme.background_rgb();
                                            let tfg = input.theme.foreground_rgb();
                                            let blue = input.theme.ansi_rgb(4);
                                            let green = input.theme.ansi_rgb(2);
                                            Frame::NONE
                                                .fill(Color32::from_rgb(tbg[0], tbg[1], tbg[2]))
                                                .stroke(Stroke::new(1.0, p.border_subtle))
                                                .corner_radius(CornerRadius::same(9))
                                                .inner_margin(Margin::symmetric(14, 12))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("PS ~/aeterm>")
                                                                .font(egui::FontId::monospace(12.5))
                                                                .color(Color32::from_rgb(
                                                                    blue[0], blue[1], blue[2],
                                                                )),
                                                        );
                                                        ui.label(
                                                            RichText::new("cargo test --workspace")
                                                                .font(egui::FontId::monospace(12.5))
                                                                .color(Color32::from_rgb(
                                                                    tfg[0], tfg[1], tfg[2],
                                                                )),
                                                        );
                                                    });
                                                    ui.label(
                                                        RichText::new(
                                                            "test result: ok. 你好世界 -> !== ===",
                                                        )
                                                        .font(egui::FontId::monospace(12.5))
                                                        .color(Color32::from_rgb(
                                                            green[0], green[1], green[2],
                                                        )),
                                                    );
                                                });
                                        }
                                        SettingsTab::Behavior => {
                                            ui.label(
                                                RichText::new(tr.settings_language)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.add_space(6.0);
                                            if let Some(lang) = linear_segmented(
                                                ui,
                                                "language_seg",
                                                input.language,
                                                &[
                                                    (LanguageConfig::Auto, tr.lang_auto),
                                                    (LanguageConfig::ZhCn, "简体中文"),
                                                    (LanguageConfig::EnUs, "English"),
                                                ],
                                                &p,
                                            ) {
                                                actions.push(UiAction::SetLanguage(lang));
                                            }

                                            ui.add_space(14.0);
                                            ui.label(
                                                RichText::new(tr.settings_cursor_style)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.add_space(6.0);
                                            if let Some(style) = linear_segmented(
                                                ui,
                                                "cursor_style_seg",
                                                input.cursor_style,
                                                &[
                                                    (CursorStyleConfig::Beam, tr.cursor_bar),
                                                    (CursorStyleConfig::Block, tr.cursor_block),
                                                    (
                                                        CursorStyleConfig::Underline,
                                                        tr.cursor_underline,
                                                    ),
                                                ],
                                                &p,
                                            ) {
                                                actions.push(UiAction::SetCursorStyle(style));
                                            }

                                            ui.add_space(14.0);
                                            if linear_toggle(
                                                ui,
                                                "toggle_blink",
                                                input.cursor_blink,
                                                tr.toggle_blink_title,
                                                tr.toggle_blink_sub,
                                                &p,
                                            ) {
                                                actions.push(UiAction::ToggleCursorBlink);
                                            }
                                            ui.add_space(8.0);
                                            if linear_toggle(
                                                ui,
                                                "toggle_copy_on_select",
                                                input.copy_on_select,
                                                tr.toggle_copy_on_select_title,
                                                tr.toggle_copy_on_select_sub,
                                                &p,
                                            ) {
                                                actions.push(UiAction::ToggleCopyOnSelect);
                                            }
                                            ui.add_space(8.0);
                                            if linear_toggle(
                                                ui,
                                                "toggle_restore_snapshot",
                                                input.restore_snapshot,
                                                tr.toggle_restore_snapshot_title,
                                                tr.toggle_restore_snapshot_sub,
                                                &p,
                                            ) {
                                                actions.push(UiAction::ToggleRestoreSnapshot);
                                            }

                                            ui.add_space(14.0);
                                            ui.label(
                                                RichText::new(tr.settings_agent_section)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.add_space(6.0);
                                            draw_agent_hook_row(
                                                ui,
                                                tr.settings_agy_title,
                                                tr.settings_agy_sub,
                                                input.agy_hook_status,
                                                UiAction::InstallAgyHook,
                                                UiAction::UninstallAgyHook,
                                                tr,
                                                &p,
                                                &mut actions,
                                            );
                                            ui.add_space(8.0);
                                            draw_agent_hook_row(
                                                ui,
                                                tr.settings_codex_title,
                                                tr.settings_codex_sub,
                                                input.codex_hook_status,
                                                UiAction::InstallCodexHook,
                                                UiAction::UninstallCodexHook,
                                                tr,
                                                &p,
                                                &mut actions,
                                            );
                                        }
                                    });
                            },
                        );

                        // Footer bar
                        let ftr_r = egui::Rect::from_min_max(
                            egui::pos2(hdr_r.min.x, body_rect.max.y),
                            egui::pos2(hdr_r.max.x, body_rect.max.y + footer_h),
                        );
                        ui.painter().line_segment(
                            [
                                egui::pos2(ftr_r.min.x, ftr_r.min.y + 0.5),
                                egui::pos2(ftr_r.max.x, ftr_r.min.y + 0.5),
                            ],
                            Stroke::new(1.0, p.border_subtle),
                        );
                        ui.painter().text(
                            egui::pos2(ftr_r.min.x + 20.0, ftr_r.center().y),
                            egui::Align2::LEFT_CENTER,
                            truncate_path(input.config_path, 48),
                            egui::FontId::monospace(10.5),
                            p.text_muted,
                        );
                        let save_r = egui::Rect::from_min_size(
                            egui::pos2(ftr_r.max.x - 164.0, ftr_r.center().y - 15.0),
                            Vec2::new(146.0, 30.0),
                        );
                        let save_resp =
                            ui.interact(save_r, Id::unique("settings_save_btn"), Sense::click());
                        ui.painter().rect_filled(
                            save_r,
                            CornerRadius::same(7),
                            if save_resp.hovered() {
                                p.accent.gamma_multiply(1.1)
                            } else {
                                p.accent
                            },
                        );
                        ui.painter().text(
                            save_r.center(),
                            egui::Align2::CENTER_CENTER,
                            tr.save_config_btn,
                            egui::FontId::proportional(12.2),
                            Color32::WHITE,
                        );
                        if save_resp.clicked() {
                            actions.push(UiAction::SaveConfig);
                        }
                    });
            });
    }

    // ─── 7. Command Palette (`Ctrl+Shift+P` / `F2`) ──────────────────────────
    if state.show_palette {
        if draw_modal_scrim(&ctx, "palette_scrim", &p) {
            actions.push(UiAction::ClosePalette);
        }
        let items = filtered_palette_items(&state.palette_query);
        if state.palette_selected >= items.len() {
            state.palette_selected = 0;
        }
        if ui.input(|i| i.key_pressed(Key::ArrowDown)) && !items.is_empty() {
            state.palette_selected = (state.palette_selected + 1) % items.len();
        }
        if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !items.is_empty() {
            state.palette_selected = (state.palette_selected + items.len() - 1) % items.len();
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            actions.push(UiAction::ClosePalette);
        }
        if ui.input(|i| i.key_pressed(Key::Enter)) {
            if let Some(item) = items.get(state.palette_selected) {
                actions.push(UiAction::ExecutePalette(item.cmd));
                actions.push(UiAction::ClosePalette);
            }
        }

        egui::Area::new(Id::unique("command_palette"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 96.0))
            .show(&ctx, |ui| {
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border_strong))
                    .corner_radius(CornerRadius::same(13))
                    .inner_margin(Margin::ZERO)
                    .shadow(egui::Shadow {
                        offset: [0, 14],
                        blur: 40,
                        spread: 0,
                        color: Color32::from_black_alpha(170),
                    })
                    .show(ui, |ui| {
                        ui.set_width(520.0);
                        // Search input header
                        Frame::NONE
                            .inner_margin(Margin::symmetric(16, 12))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    let (sr, _) =
                                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                    icons::draw_search(ui.painter(), sr.center(), p.accent);
                                    let te = ui.add(
                                        egui::TextEdit::singleline(&mut state.palette_query)
                                            .hint_text("Search commands...")
                                            .frame(egui::Frame::NONE)
                                            .font(egui::FontId::proportional(14.0))
                                            .desired_width(452.0),
                                    );
                                    if state.palette_focus_pending {
                                        te.request_focus();
                                        state.palette_focus_pending = false;
                                    }
                                });
                            });
                        let sep_r = ui.available_rect_before_wrap();
                        ui.painter().line_segment(
                            [
                                egui::pos2(sep_r.min.x, sep_r.min.y),
                                egui::pos2(sep_r.max.x, sep_r.min.y),
                            ],
                            Stroke::new(1.0, p.border_subtle),
                        );

                        Frame::NONE
                            .inner_margin(Margin::symmetric(8, 8))
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("palette_scroll")
                                    .max_height(330.0)
                                    .show(ui, |ui| {
                                        if items.is_empty() {
                                            Frame::NONE
                                                .inner_margin(Margin::symmetric(12, 18))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("No matching commands")
                                                            .color(p.text_muted),
                                                    );
                                                });
                                        }
                                        for (i, item) in items.iter().enumerate() {
                                            let is_sel = i == state.palette_selected;
                                            let row_resp = Frame::NONE
                                                .fill(if is_sel {
                                                    p.accent_soft
                                                } else {
                                                    Color32::TRANSPARENT
                                                })
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(Margin::symmetric(10, 7))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.add_sized(
                                                            Vec2::new(68.0, 18.0),
                                                            egui::Label::new(
                                                                RichText::new(item.category)
                                                                    .size(11.0)
                                                                    .color(if is_sel {
                                                                        p.accent
                                                                    } else {
                                                                        p.text_muted
                                                                    }),
                                                            )
                                                            .halign(Align::Min),
                                                        );
                                                        ui.label(
                                                            RichText::new(item.label)
                                                                .size(12.8)
                                                                .color(p.text_primary),
                                                        );
                                                        if !item.shortcut.is_empty() {
                                                            ui.with_layout(
                                                                Layout::right_to_left(
                                                                    Align::Center,
                                                                ),
                                                                |ui| {
                                                                    draw_keycap(
                                                                        ui,
                                                                        item.shortcut,
                                                                        &p,
                                                                    );
                                                                },
                                                            );
                                                        }
                                                    });
                                                })
                                                .response;

                                            let click = ui.interact(
                                                row_resp.rect,
                                                ui.scope_id().with(("pal_item", i)),
                                                Sense::click(),
                                            );
                                            if click.hovered() {
                                                state.palette_selected = i;
                                            }
                                            if click.clicked() {
                                                actions.push(UiAction::ExecutePalette(item.cmd));
                                                actions.push(UiAction::ClosePalette);
                                            }
                                        }
                                    });
                            });
                    });
            });
    }

    // ─── 8. Right-Click Terminal Context Menu ────────────────────────────────
    if let Some(pos) = state.context_menu_pos {
        egui::Area::new(Id::unique("term_context_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(&ctx, |ui| {
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border_strong))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(6, 6))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_black_alpha(150),
                    })
                    .show(ui, |ui| {
                        ui.set_min_width(196.0);
                        let mut close = false;
                        if ui
                            .add_enabled(
                                input.has_selection,
                                egui::Button::new(tr.ctx_copy),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::CopySelection);
                            close = true;
                        }
                        if ui.button(tr.ctx_paste).clicked() {
                            actions.push(UiAction::PasteClipboard);
                            close = true;
                        }
                        ui.separator();
                        if ui.button(tr.ctx_find).clicked() {
                            actions.push(UiAction::OpenFind);
                            close = true;
                        }
                        if ui.button(tr.ctx_clear).clicked() {
                            actions.push(UiAction::ClearTerminal);
                            close = true;
                        }
                        if ui.button(tr.menu_settings).clicked() {
                            actions.push(UiAction::ToggleSettings);
                            close = true;
                        }
                        if close || ui.input(|i| i.key_pressed(Key::Escape)) {
                            state.context_menu_pos = None;
                        }
                    });
            });
    }

    // ─── 9. New Workspace Modal (`Ctrl+Shift+N`) ──────────────────────────────
    if state.show_new_workspace {
        if draw_modal_scrim(&ctx, "new_ws_scrim", &p)
            || ui.input(|i| i.key_pressed(Key::Escape))
        {
            state.show_new_workspace = false;
            state.new_ws_error = None;
        }
        let sanitized = sanitize_dir_path(&state.new_ws_dir);
        let dir_empty = sanitized.as_os_str().is_empty();
        let dir_exists = !dir_empty && sanitized.exists();
        let dir_is_dir = dir_exists && sanitized.is_dir();

        egui::Area::new(Id::unique("new_workspace_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border_strong))
                    .corner_radius(CornerRadius::same(13))
                    .inner_margin(Margin::symmetric(22, 18))
                    .shadow(egui::Shadow {
                        offset: [0, 16],
                        blur: 44,
                        spread: 0,
                        color: Color32::from_black_alpha(170),
                    })
                    .show(ui, |ui| {
                        ui.set_width(440.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr.new_ws_title)
                                    .size(15.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (cr, cresp) =
                                    ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                                if cresp.hovered() {
                                    ui.painter().rect_filled(
                                        cr,
                                        CornerRadius::same(5),
                                        p.surface_card_hover,
                                    );
                                }
                                icons::draw_close(ui.painter(), cr.center(), p.text_muted, 3.8);
                                if cresp.clicked() {
                                    state.show_new_workspace = false;
                                    state.new_ws_error = None;
                                }
                            });
                        });

                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(tr.new_ws_dir_label)
                                .size(10.0)
                                .strong()
                                .color(p.text_muted),
                        );
                        ui.add_space(5.0);
                        let mut submitted_by_enter = false;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let dir_te = ui.add(
                                egui::TextEdit::singleline(&mut state.new_ws_dir)
                                    .hint_text(r"D:\path\to\project")
                                    .desired_width(342.0)
                                    .margin(Margin::symmetric(10, 7)),
                            );
                            if state.new_ws_focus_pending {
                                dir_te.request_focus();
                                state.new_ws_focus_pending = false;
                            }
                            if dir_te.changed() {
                                state.new_ws_error = None;
                            }
                            if dir_te.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                submitted_by_enter = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(tr.new_ws_browse).size(12.2))
                                        .min_size(Vec2::new(82.0, 30.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::BrowseWorkspaceDir);
                            }
                        });

                        ui.add_space(5.0);
                        if let Some(ref err) = state.new_ws_error {
                            ui.label(RichText::new(err).size(11.2).color(p.toast_err));
                        } else if dir_empty {
                            ui.label(
                                RichText::new(tr.new_ws_dir_hint)
                                    .size(11.2)
                                    .color(p.text_muted),
                            );
                        } else if dir_is_dir {
                            ui.label(
                                RichText::new(tr.new_ws_dir_found)
                                    .size(11.2)
                                    .color(p.toast_fg),
                            );
                        } else if dir_exists {
                            ui.label(
                                RichText::new(tr.new_ws_dir_is_file)
                                    .size(11.2)
                                    .color(p.toast_err),
                            );
                        } else {
                            ui.label(
                                RichText::new(tr.new_ws_dir_missing)
                                    .size(11.2)
                                    .color(p.toast_err),
                            );
                        }

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(tr.new_ws_name_label)
                                .size(10.0)
                                .strong()
                                .color(p.text_muted),
                        );
                        ui.add_space(5.0);
                        let name_te = ui.add(
                            egui::TextEdit::singleline(&mut state.new_ws_name)
                                .hint_text(tr.new_ws_name_hint)
                                .desired_width(432.0)
                                .margin(Margin::symmetric(10, 7)),
                        );
                        if name_te.changed() {
                            state.new_ws_name_edited = !state.new_ws_name.trim().is_empty();
                        }
                        if name_te.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            submitted_by_enter = true;
                        }

                        if submitted_by_enter && dir_is_dir {
                            actions.push(UiAction::CreateWorkspace {
                                name: state.new_ws_name.trim().to_string(),
                                root_dir: sanitized.clone(),
                                create_dir_if_missing: false,
                                start_dormant: state.new_ws_start_dormant,
                            });
                        }

                        ui.add_space(10.0);
                        ui.checkbox(
                            &mut state.new_ws_start_dormant,
                            RichText::new(tr.ws_start_dormant_label)
                                .size(11.5)
                                .color(p.text_secondary),
                        );

                        ui.add_space(14.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if !dir_empty && dir_is_dir {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(tr.new_ws_create).color(Color32::WHITE),
                                        )
                                        .fill(p.accent)
                                        .stroke(Stroke::NONE)
                                        .min_size(Vec2::new(84.0, 30.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(UiAction::CreateWorkspace {
                                        name: state.new_ws_name.trim().to_string(),
                                        root_dir: sanitized.clone(),
                                        create_dir_if_missing: false,
                                        start_dormant: state.new_ws_start_dormant,
                                    });
                                }
                            } else if !dir_empty && !dir_exists {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(tr.new_ws_create_and_add)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(p.accent)
                                        .stroke(Stroke::NONE)
                                        .min_size(Vec2::new(148.0, 30.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(UiAction::CreateWorkspace {
                                        name: state.new_ws_name.trim().to_string(),
                                        root_dir: sanitized.clone(),
                                        create_dir_if_missing: true,
                                        start_dormant: state.new_ws_start_dormant,
                                    });
                                }
                            } else {
                                ui.add_enabled(
                                    false,
                                    egui::Button::new(tr.new_ws_create)
                                        .min_size(Vec2::new(84.0, 30.0)),
                                );
                            }

                            if ui
                                .add(
                                    egui::Button::new(tr.new_ws_cancel)
                                        .min_size(Vec2::new(76.0, 30.0)),
                                )
                                .clicked()
                            {
                                state.show_new_workspace = false;
                                state.new_ws_error = None;
                            }
                        });
                    });
            });
    }

    // ─── 9.5 Edit Workspace Settings Modal ───────────────────────────────────
    if state.editing_workspace.is_some() {
        let mut close_editor = false;
        if draw_modal_scrim(&ctx, "edit_ws_scrim", &p)
            || ui.input(|i| i.key_pressed(Key::Escape))
        {
            close_editor = true;
        }
        if !close_editor {
            let mut capture_ws: Option<usize> = None;
            let mut submit_action: Option<UiAction> = None;
            if let Some(ref mut ed) = state.editing_workspace {
                let ws_has_tabs = input
                    .workspaces
                    .get(ed.ws_idx)
                    .is_some_and(|w| !w.tabs.is_empty());
                let sanitized = sanitize_dir_path(&ed.root_dir);
                let dir_empty = sanitized.as_os_str().is_empty();
                let dir_exists = !dir_empty && sanitized.exists();
                let dir_is_dir = dir_exists && sanitized.is_dir();

                egui::Area::new(Id::unique("edit_workspace_modal"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .show(&ctx, |ui| {
                        Frame::NONE
                            .fill(p.overlay_bg)
                            .stroke(Stroke::new(1.0, p.border_strong))
                            .corner_radius(CornerRadius::same(13))
                            .inner_margin(Margin::symmetric(22, 18))
                            .shadow(egui::Shadow {
                                offset: [0, 16],
                                blur: 44,
                                spread: 0,
                                color: Color32::from_black_alpha(170),
                            })
                            .show(ui, |ui| {
                                ui.set_width(560.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(tr.ws_edit_title)
                                            .size(15.0)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let (cr, cresp) = ui.allocate_exact_size(
                                            Vec2::splat(22.0),
                                            Sense::click(),
                                        );
                                        if cresp.hovered() {
                                            ui.painter().rect_filled(
                                                cr,
                                                CornerRadius::same(5),
                                                p.surface_card_hover,
                                            );
                                        }
                                        icons::draw_close(
                                            ui.painter(),
                                            cr.center(),
                                            if cresp.hovered() {
                                                p.text_primary
                                            } else {
                                                p.text_muted
                                            },
                                            4.2,
                                        );
                                        if cresp.clicked() {
                                            close_editor = true;
                                        }
                                    });
                                });
                                ui.add_space(10.0);

                                let max_body_h = (ctx.content_rect().height() - 210.0).max(200.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("edit_ws_body_scroll")
                                    .max_height(max_body_h)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        // Section: General
                                        ui.label(
                                            RichText::new(tr.ws_section_general)
                                                .size(10.0)
                                                .strong()
                                                .color(p.text_muted),
                                        );
                                        ui.add_space(5.0);
                                        ui.label(
                                            RichText::new(tr.new_ws_name_label)
                                                .size(11.0)
                                                .color(p.text_secondary),
                                        );
                                        let name_te = ui.add(
                                            egui::TextEdit::singleline(&mut ed.name)
                                                .hint_text(tr.new_ws_name_hint)
                                                .desired_width(544.0)
                                                .margin(Margin::symmetric(8, 6)),
                                        );
                                        if ed.focus_pending {
                                            name_te.request_focus();
                                            ed.focus_pending = false;
                                        }

                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new(tr.new_ws_dir_label)
                                                .size(11.0)
                                                .color(p.text_secondary),
                                        );
                                        ui.horizontal(|ui| {
                                            let dir_te = ui.add(
                                                egui::TextEdit::singleline(&mut ed.root_dir)
                                                    .hint_text(tr.new_ws_dir_hint)
                                                    .desired_width(452.0)
                                                    .margin(Margin::symmetric(8, 6)),
                                            );
                                            if dir_te.changed() {
                                                ed.error = None;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(tr.new_ws_browse)
                                                        .min_size(Vec2::new(80.0, 28.0)),
                                                )
                                                .clicked()
                                            {
                                                actions.push(UiAction::BrowseEditWorkspaceDir);
                                            }
                                        });
                                        if let Some(ref err) = ed.error {
                                            ui.label(
                                                RichText::new(err).size(11.0).color(p.toast_err),
                                            );
                                        } else if dir_is_dir {
                                            ui.label(
                                                RichText::new(tr.new_ws_dir_found)
                                                    .size(10.8)
                                                    .color(p.toast_fg),
                                            );
                                        } else if dir_exists {
                                            ui.label(
                                                RichText::new(tr.new_ws_dir_is_file)
                                                    .size(10.8)
                                                    .color(p.toast_err),
                                            );
                                        } else if !dir_empty {
                                            ui.label(
                                                RichText::new(tr.new_ws_dir_missing)
                                                    .size(10.8)
                                                    .color(p.toast_err),
                                            );
                                        }

                                        ui.add_space(14.0);
                                        ui.separator();
                                        ui.add_space(10.0);

                                        // Section: Workspace Profile
                                        ui.label(
                                            RichText::new(tr.ws_section_profile)
                                                .size(10.0)
                                                .strong()
                                                .color(p.text_muted),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(tr.ws_default_shell_label)
                                                    .size(11.5)
                                                    .color(p.text_secondary),
                                            );
                                            let current_sh_label = ed
                                                .default_shell
                                                .as_deref()
                                                .and_then(|id| {
                                                    input
                                                        .shells
                                                        .iter()
                                                        .find(|s| s.id == id)
                                                        .map(|s| s.name.as_str())
                                                        .or(Some(id))
                                                })
                                                .unwrap_or(tr.ws_global_default);
                                            egui::ComboBox::from_id_salt("edit_ws_shell_combo")
                                                .selected_text(current_sh_label)
                                                .width(220.0)
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_label(
                                                            ed.default_shell.is_none(),
                                                            tr.ws_global_default,
                                                        )
                                                        .clicked()
                                                    {
                                                        ed.default_shell = None;
                                                    }
                                                    for sh in input.shells {
                                                        if ui
                                                            .selectable_label(
                                                                ed.default_shell.as_deref()
                                                                    == Some(sh.id.as_str()),
                                                                &sh.name,
                                                            )
                                                            .clicked()
                                                        {
                                                            ed.default_shell = Some(sh.id.clone());
                                                        }
                                                    }
                                                });
                                        });

                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new(tr.ws_init_cmd_label)
                                                .size(11.5)
                                                .color(p.text_secondary),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut ed.init_command)
                                                .hint_text(tr.ws_init_cmd_hint)
                                                .font(egui::TextStyle::Monospace)
                                                .desired_width(544.0)
                                                .margin(Margin::symmetric(8, 6)),
                                        );

                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(tr.ws_env_label)
                                                    .size(11.5)
                                                    .color(p.text_secondary),
                                            );
                                            if ui.small_button(tr.ws_env_add).clicked() {
                                                ed.env_rows.push((String::new(), String::new()));
                                            }
                                        });
                                        let mut remove_env_idx: Option<usize> = None;
                                        for (i, (k, v)) in ed.env_rows.iter_mut().enumerate() {
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(k)
                                                        .id_salt(("ed_env_k", i))
                                                        .hint_text(tr.ws_env_key_hint)
                                                        .font(egui::TextStyle::Monospace)
                                                        .desired_width(180.0),
                                                );
                                                ui.label(
                                                    RichText::new("=").color(p.text_muted),
                                                );
                                                ui.add(
                                                    egui::TextEdit::singleline(v)
                                                        .id_salt(("ed_env_v", i))
                                                        .hint_text(tr.ws_env_val_hint)
                                                        .font(egui::TextStyle::Monospace)
                                                        .desired_width(290.0),
                                                );
                                                if ui.small_button("×").clicked() {
                                                    remove_env_idx = Some(i);
                                                }
                                            });
                                        }
                                        if let Some(i) = remove_env_idx {
                                            ed.env_rows.remove(i);
                                        }

                                        ui.add_space(14.0);
                                        ui.separator();
                                        ui.add_space(10.0);

                                        // Section: Launch Template
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(tr.ws_section_template)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(p.text_muted),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if ui.small_button(tr.ws_template_add).clicked()
                                                    {
                                                        ed.template_rows.push(LaunchTabDraft {
                                                            title: String::new(),
                                                            shell_id: None,
                                                            cwd: String::new(),
                                                            command: String::new(),
                                                        });
                                                    }
                                                    if ws_has_tabs
                                                        && ui
                                                            .small_button(tr.ws_template_capture)
                                                            .clicked()
                                                    {
                                                        capture_ws = Some(ed.ws_idx);
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(6.0);
                                        if ed.template_rows.is_empty() {
                                            ui.label(
                                                RichText::new(tr.ws_template_empty)
                                                    .size(11.2)
                                                    .color(p.text_muted),
                                            );
                                        }
                                        let row_count = ed.template_rows.len();
                                        let mut tpl_remove: Option<usize> = None;
                                        let mut tpl_swap: Option<(usize, usize)> = None;
                                        for (i, row) in ed.template_rows.iter_mut().enumerate() {
                                            Frame::NONE
                                                .fill(p.surface_card)
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(Margin::symmetric(8, 6))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut row.title,
                                                            )
                                                            .id_salt(("tpl_title", i))
                                                            .hint_text(tr.ws_tpl_title_hint)
                                                            .desired_width(170.0),
                                                        );
                                                        let sh_lbl = row
                                                            .shell_id
                                                            .as_deref()
                                                            .and_then(|id| {
                                                                input
                                                                    .shells
                                                                    .iter()
                                                                    .find(|s| s.id == id)
                                                                    .map(|s| s.name.as_str())
                                                                    .or(Some(id))
                                                            })
                                                            .unwrap_or(tr.ws_ws_default);
                                                        egui::ComboBox::from_id_salt((
                                                            "tpl_shell",
                                                            i,
                                                        ))
                                                        .selected_text(sh_lbl)
                                                        .width(150.0)
                                                        .show_ui(ui, |ui| {
                                                            if ui
                                                                .selectable_label(
                                                                    row.shell_id.is_none(),
                                                                    tr.ws_ws_default,
                                                                )
                                                                .clicked()
                                                            {
                                                                row.shell_id = None;
                                                            }
                                                            for sh in input.shells {
                                                                if ui
                                                                    .selectable_label(
                                                                        row.shell_id.as_deref()
                                                                            == Some(sh.id.as_str()),
                                                                        &sh.name,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    row.shell_id =
                                                                        Some(sh.id.clone());
                                                                }
                                                            }
                                                        });
                                                        if i > 0
                                                            && ui.small_button("↑").clicked()
                                                        {
                                                            tpl_swap = Some((i, i - 1));
                                                        }
                                                        if i + 1 < row_count
                                                            && ui.small_button("↓").clicked()
                                                        {
                                                            tpl_swap = Some((i, i + 1));
                                                        }
                                                        if ui.small_button("×").clicked() {
                                                            tpl_remove = Some(i);
                                                        }
                                                    });
                                                    ui.add_space(4.0);
                                                    ui.horizontal(|ui| {
                                                        ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut row.command,
                                                            )
                                                            .id_salt(("tpl_cmd", i))
                                                            .hint_text(tr.ws_tpl_cmd_hint)
                                                            .font(egui::TextStyle::Monospace)
                                                            .desired_width(275.0),
                                                        );
                                                        ui.add(
                                                            egui::TextEdit::singleline(&mut row.cwd)
                                                                .id_salt(("tpl_cwd", i))
                                                                .hint_text(tr.ws_tpl_cwd_hint)
                                                                .font(egui::TextStyle::Monospace)
                                                                .desired_width(235.0),
                                                        );
                                                    });
                                                });
                                            ui.add_space(4.0);
                                        }
                                        if let Some((a, b)) = tpl_swap {
                                            ed.template_rows.swap(a, b);
                                        }
                                        if let Some(i) = tpl_remove {
                                            ed.template_rows.remove(i);
                                        }
                                    });

                                ui.add_space(14.0);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if !dir_empty && (dir_is_dir || !dir_exists) {
                                        let label = if dir_is_dir {
                                            tr.ws_save
                                        } else {
                                            tr.ws_create_and_save
                                        };
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(label).color(Color32::WHITE),
                                                )
                                                .fill(p.accent)
                                                .stroke(Stroke::NONE)
                                                .min_size(Vec2::new(96.0, 30.0)),
                                            )
                                            .clicked()
                                        {
                                            submit_action =
                                                Some(UiAction::UpdateWorkspaceSettings {
                                                    idx: ed.ws_idx,
                                                    name: ed.name.clone(),
                                                    root_dir: sanitized.clone(),
                                                    create_dir_if_missing: !dir_exists,
                                                    profile: WorkspaceProfile {
                                                        default_shell: ed.default_shell.clone(),
                                                        env: ed.env_rows.clone(),
                                                        init_command: {
                                                            let t = ed.init_command.trim();
                                                            (!t.is_empty()).then(|| t.to_string())
                                                        },
                                                    },
                                                    launch_template: ed
                                                        .template_rows
                                                        .iter()
                                                        .map(LaunchTabDraft::to_spec)
                                                        .collect(),
                                                });
                                        }
                                    } else {
                                        ui.add_enabled(
                                            false,
                                            egui::Button::new(tr.ws_save)
                                                .min_size(Vec2::new(84.0, 30.0)),
                                        );
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(tr.new_ws_cancel)
                                                .min_size(Vec2::new(76.0, 30.0)),
                                        )
                                        .clicked()
                                    {
                                        close_editor = true;
                                    }
                                });
                            });
                    });
            }
            if let Some(ws_idx) = capture_ws {
                actions.push(UiAction::CaptureTemplateIntoEditor(ws_idx));
            }
            if let Some(act) = submit_action {
                actions.push(act);
            }
        }
        if close_editor {
            state.editing_workspace = None;
        }
    }

    // ─── 10. MRU Tab Switcher Floating Card (`Ctrl+Tab`) ─────────────────────
    if let Some(ref sw) = state.tab_switcher {
        if draw_modal_scrim(&ctx, "switcher_scrim", &p) {
            state.tab_switcher = None;
        } else if let Some(ws) = input.workspaces.get(input.active_workspace) {
            let sw_order = sw.order.clone();
            let sw_selected = sw.selected;
            egui::Area::new(Id::unique("tab_switcher_overlay"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    Frame::NONE
                        .fill(p.overlay_bg)
                        .stroke(Stroke::new(1.0, p.border_strong))
                        .corner_radius(CornerRadius::same(13))
                        .inner_margin(Margin::symmetric(14, 12))
                        .shadow(egui::Shadow {
                            offset: [0, 14],
                            blur: 40,
                            spread: 0,
                            color: Color32::from_black_alpha(170),
                        })
                        .show(ui, |ui| {
                            ui.set_width(400.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr.switcher_title)
                                        .size(13.5)
                                        .strong()
                                        .color(p.text_primary),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(tr.switcher_hint)
                                            .size(10.5)
                                            .color(p.text_muted),
                                    );
                                });
                            });
                            ui.add_space(10.0);
                            for (i, tid) in sw_order.iter().enumerate() {
                                let Some((tab_idx, tab)) =
                                    ws.tabs.iter().enumerate().find(|(_, t)| t.id == *tid)
                                else {
                                    continue;
                                };
                                let is_sel = i == sw_selected;
                                let active_ws_meta = input
                                    .workspace_tabs_meta
                                    .get(input.active_workspace)
                                    .map(Vec::as_slice)
                                    .unwrap_or(&[]);
                                let meta = active_ws_meta.get(tab_idx);
                                let tab_kind = meta
                                    .map(|m| m.shell_kind)
                                    .unwrap_or(input.active_shell_kind);
                                let tab_exited = meta.is_some_and(|m| m.exited);
                                let tab_agent = meta.is_some_and(|m| m.is_agent);
                                let tab_state = meta
                                    .map(|m| m.agent_state)
                                    .unwrap_or(AgentState::Idle);
                                let tab_unread = meta.is_some_and(|m| m.unread_attention);
                                let sw_title = meta
                                    .map(|m| m.display_title.as_str())
                                    .unwrap_or_else(|| tab.display_title());
                                let icon_col = if tab_exited {
                                    p.text_muted.linear_multiply(0.6)
                                } else {
                                    shell_accent(tab_kind, &p)
                                };
                                let row_resp = Frame::NONE
                                    .fill(if is_sel {
                                        p.accent_soft
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(if is_sel {
                                        Stroke::new(1.0, p.accent.linear_multiply(0.45))
                                    } else {
                                        Stroke::NONE
                                    })
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 8.0;
                                            let (ir, _) = ui.allocate_exact_size(
                                                Vec2::splat(16.0),
                                                Sense::hover(),
                                            );
                                            if tab_agent
                                                || tab_exited
                                                || tab_state != AgentState::Idle
                                            {
                                                draw_status_dot(
                                                    &ctx,
                                                    ui.painter(),
                                                    ir.center(),
                                                    tab_state,
                                                    tab_unread,
                                                    tab_exited,
                                                    &p,
                                                );
                                            } else {
                                                icons::draw_shell_icon(
                                                    ui.painter(),
                                                    ir.center(),
                                                    tab_kind,
                                                    icon_col,
                                                );
                                            }
                                            ui.label(
                                                RichText::new(truncate_label(sw_title, 28))
                                                    .size(12.8)
                                                    .color(p.text_primary),
                                            );
                                            if tab_exited {
                                                ui.label(
                                                    RichText::new(tr.tab_exited)
                                                        .size(10.5)
                                                        .color(Color32::from_rgb(232, 197, 116)),
                                                );
                                            }
                                            if tab_idx < 9 {
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        draw_keycap(
                                                            ui,
                                                            &format!("Ctrl+{}", tab_idx + 1),
                                                            &p,
                                                        );
                                                    },
                                                );
                                            }
                                        });
                                    })
                                    .response;
                                let click = ui.interact(
                                    row_resp.rect,
                                    ui.scope_id().with(("sw_item", i)),
                                    Sense::click(),
                                );
                                if click.clicked() {
                                    actions.push(UiAction::CommitTabSwitcher(*tid));
                                }
                            }
                        });
                });
        }
    }

    let any_popup = egui::Popup::is_any_open(&ctx);
    let egui_kb_surface = state.any_modal_open()
        || state.tab_switcher.is_some()
        || state.context_menu_pos.is_some()
        || any_popup
        || ctx.text_edit_focused();
    if !egui_kb_surface {
        if let Some(focused_id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(focused_id));
        }
    }

    UiFrameOutput {
        actions,
        terminal_viewport_logical: Rect::new(
            central.min.x,
            central.min.y,
            central.width(),
            central.height(),
        ),
        egui_wants_keyboard: egui_kb_surface,
        egui_wants_pointer: ctx.egui_wants_pointer_input()
            || state.any_modal_open()
            || state.context_menu_pos.is_some()
            || state.tab_switcher.is_some()
            || state.resizing_sidebar,
    }
}

fn resolve_ws_rename(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn resolve_tab_rename(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn resolve_inline_rename_event(
    escape_pressed: bool,
    enter_pressed: bool,
    lost_focus: bool,
) -> InlineRenameResult {
    // Check Escape before lost_focus because egui also flags lost_focus on Escape.
    if escape_pressed {
        InlineRenameResult::Cancel
    } else if enter_pressed || lost_focus {
        InlineRenameResult::Commit
    } else {
        InlineRenameResult::Editing
    }
}

fn draw_inline_rename(
    ui: &mut Ui,
    rect: egui::Rect,
    buf: &mut String,
    focus_pending: &mut bool,
) -> InlineRenameResult {
    let out = ui
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            egui::TextEdit::singleline(buf)
                .desired_width(rect.width())
                .show(ui)
        })
        .inner;
    if *focus_pending {
        out.response.request_focus();
        let char_len = buf.chars().count();
        let mut te_state = out.state;
        te_state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(char_len),
        )));
        te_state.store(ui.ctx(), out.response.id);
        *focus_pending = false;
        return InlineRenameResult::Editing;
    }

    let escape = ui.input(|i| i.key_pressed(Key::Escape));
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    let result = resolve_inline_rename_event(escape, enter, out.response.lost_focus());
    if result != InlineRenameResult::Editing && out.response.has_focus() {
        ui.ctx()
            .memory_mut(|m| m.surrender_focus(out.response.id));
    }
    result
}

fn draw_modal_scrim(ctx: &Context, id_salt: &str, p: &FluentPalette) -> bool {
    let screen = ctx.content_rect();
    let mut clicked = false;
    egui::Area::new(Id::unique(id_salt))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, 0.0, p.scrim);
            clicked = resp.clicked();
        });
    clicked
}

fn draw_keycap(ui: &mut Ui, text: &str, p: &FluentPalette) {
    Frame::NONE
        .fill(p.keycap_bg)
        .stroke(Stroke::new(1.0, p.keycap_border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).color(p.text_muted));
        });
}

fn linear_toggle(
    ui: &mut Ui,
    id_salt: &str,
    checked: bool,
    label: &str,
    subtitle: &str,
    p: &FluentPalette,
) -> bool {
    let row_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 38.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.surface_card);
    }
    ui.painter().text(
        egui::pos2(rect.min.x + 8.0, rect.min.y + 12.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.8),
        p.text_primary,
    );
    ui.painter().text(
        egui::pos2(rect.min.x + 8.0, rect.max.y - 10.0),
        egui::Align2::LEFT_CENTER,
        subtitle,
        egui::FontId::proportional(11.0),
        p.text_muted,
    );
    let sw_rect = egui::Rect::from_center_size(
        egui::pos2(rect.max.x - 24.0, rect.center().y),
        Vec2::new(34.0, 18.0),
    );
    ui.painter().rect_filled(
        sw_rect,
        CornerRadius::same(9),
        if checked {
            p.accent
        } else {
            p.surface_elevated
        },
    );
    ui.painter().rect_stroke(
        sw_rect,
        CornerRadius::same(9),
        Stroke::new(1.0, if checked { p.accent } else { p.border_strong }),
        egui::StrokeKind::Inside,
    );
    let knob_x = if checked {
        sw_rect.max.x - 9.0
    } else {
        sw_rect.min.x + 9.0
    };
    ui.painter().circle_filled(
        egui::pos2(knob_x, sw_rect.center().y),
        6.5,
        Color32::WHITE,
    );
    let _ = id_salt;
    resp.clicked()
}

fn linear_slider(
    ui: &mut Ui,
    id_salt: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    label: &str,
    display_value: String,
    p: &FluentPalette,
) -> bool {
    let w = ui.available_width();
    let (hdr_r, _) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::hover());
    ui.painter().text(
        egui::pos2(hdr_r.min.x, hdr_r.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.2),
        p.text_secondary,
    );
    ui.painter().text(
        egui::pos2(hdr_r.max.x, hdr_r.center().y),
        egui::Align2::RIGHT_CENTER,
        display_value,
        egui::FontId::monospace(11.2),
        p.text_muted,
    );

    let (track_area, resp) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::click_and_drag());
    let track_r = egui::Rect::from_center_size(
        track_area.center(),
        Vec2::new((w - 12.0).max(40.0), 4.0),
    );
    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(f32::EPSILON);
    let mut changed = false;

    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - track_r.min.x) / track_r.width().max(1.0)).clamp(0.0, 1.0);
            let next = min + t * span;
            if (next - *value).abs() > 1e-4 {
                *value = next;
                changed = true;
            }
        }
    }

    let frac = ((*value - min) / span).clamp(0.0, 1.0);
    let knob_x = track_r.min.x + frac * track_r.width();
    ui.painter()
        .rect_filled(track_r, CornerRadius::same(2), p.surface_elevated);
    let fill_r = egui::Rect::from_min_max(track_r.min, egui::pos2(knob_x, track_r.max.y));
    ui.painter()
        .rect_filled(fill_r, CornerRadius::same(2), p.accent);
    let knob_r = if resp.hovered() || resp.dragged() {
        7.0
    } else {
        5.8
    };
    ui.painter()
        .circle_filled(egui::pos2(knob_x, track_r.center().y), knob_r, Color32::WHITE);
    ui.painter().circle_stroke(
        egui::pos2(knob_x, track_r.center().y),
        knob_r,
        Stroke::new(1.5, p.accent),
    );
    let _ = id_salt;
    changed
}

fn linear_segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: &str,
    current: T,
    items: &[(T, &str)],
    p: &FluentPalette,
) -> Option<T> {
    let w = ui.available_width();
    let h = 30.0;
    let (bar_r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    ui.painter()
        .rect_filled(bar_r, CornerRadius::same(8), p.input_bg);
    ui.painter().rect_stroke(
        bar_r,
        CornerRadius::same(8),
        Stroke::new(1.0, p.border_subtle),
        egui::StrokeKind::Inside,
    );
    let inner = bar_r.shrink(3.0);
    let seg_w = inner.width() / items.len().max(1) as f32;
    let mut picked = None;
    for (i, &(val, label)) in items.iter().enumerate() {
        let seg_r = egui::Rect::from_min_size(
            egui::pos2(inner.min.x + i as f32 * seg_w, inner.min.y),
            Vec2::new(seg_w, inner.height()),
        );
        let resp = ui.interact(
            seg_r,
            ui.scope_id().with((id_salt, i)),
            Sense::click(),
        );
        let active = current == val;
        if active {
            ui.painter()
                .rect_filled(seg_r, CornerRadius::same(6), p.surface_elevated);
            ui.painter().rect_stroke(
                seg_r,
                CornerRadius::same(6),
                Stroke::new(1.0, p.border_strong),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(seg_r, CornerRadius::same(6), p.surface_card);
        }
        ui.painter().text(
            seg_r.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(11.8),
            if active {
                p.text_primary
            } else {
                p.text_muted
            },
        );
        if resp.clicked() && !active {
            picked = Some(val);
        }
    }
    picked
}

#[allow(clippy::too_many_arguments)]
fn draw_agent_hook_row(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    status: HookInstallStatus,
    install_action: UiAction,
    uninstall_action: UiAction,
    tr: &i18n::Strings,
    p: &FluentPalette,
    actions: &mut Vec<UiAction>,
) {
    Frame::NONE
        .fill(p.surface_card)
        .stroke(Stroke::new(1.0, p.border_subtle))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).size(12.4).color(p.text_primary));
                    let (badge_txt, badge_col) = match status {
                        HookInstallStatus::Installed => {
                            (tr.settings_hook_installed_badge, p.toast_fg)
                        }
                        HookInstallStatus::OutdatedPath => (
                            tr.settings_hook_outdated_badge,
                            Color32::from_rgb(238, 179, 72),
                        ),
                        HookInstallStatus::NotInstalled => {
                            (tr.settings_hook_not_installed_badge, p.text_secondary)
                        }
                    };
                    ui.label(RichText::new(badge_txt).size(10.5).color(badge_col));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        match status {
                            HookInstallStatus::Installed => {
                                if ui
                                    .add(
                                        egui::Button::new(tr.settings_hook_uninstall)
                                            .min_size(Vec2::new(72.0, 24.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(uninstall_action);
                                }
                            }
                            HookInstallStatus::OutdatedPath => {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(tr.settings_hook_update)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(p.accent)
                                        .stroke(Stroke::NONE)
                                        .min_size(Vec2::new(82.0, 24.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(install_action);
                                }
                                if ui
                                    .add(
                                        egui::Button::new(tr.settings_hook_uninstall)
                                            .min_size(Vec2::new(60.0, 24.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(uninstall_action);
                                }
                            }
                            HookInstallStatus::NotInstalled => {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(tr.settings_hook_install)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(p.accent)
                                        .stroke(Stroke::NONE)
                                        .min_size(Vec2::new(98.0, 24.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(install_action);
                                }
                            }
                        }
                    });
                });
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(RichText::new(subtitle).size(10.4).color(p.text_muted)).wrap(),
                );
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn show_tab_context_menu(
    ui: &mut Ui,
    ws_idx: usize,
    idx: usize,
    tab_count: usize,
    current_title: &str,
    can_rename: bool,
    has_custom_title: bool,
    in_sidebar: bool,
    tr: &i18n::Strings,
    state: &mut UiState,
    actions: &mut Vec<UiAction>,
) {
    ui.set_min_width(196.0);
    if ui.button(tr.tab_new).clicked() {
        actions.push(UiAction::NewTabInWorkspace {
            ws_idx,
            shell_id: None,
        });
        ui.close();
    }
    if ui.button(tr.tab_duplicate).clicked() {
        actions.push(UiAction::DuplicateTabInWorkspace {
            ws_idx,
            tab_idx: idx,
        });
        ui.close();
    }
    if can_rename {
        if ui.button(tr.tab_rename).clicked() {
            state.renaming_tab = Some(RenameTabState {
                ws_idx,
                tab_idx: idx,
                buf: current_title.to_string(),
                in_sidebar,
                focus_pending: true,
            });
            ui.close();
        }
        if has_custom_title && ui.button(tr.tab_reset_auto_title).clicked() {
            actions.push(UiAction::RenameTabInWorkspace {
                ws_idx,
                tab_idx: idx,
                title: None,
            });
            ui.close();
        }
    }
    ui.separator();
    if ui.button(tr.tab_close).clicked() {
        actions.push(UiAction::CloseTabInWorkspace {
            ws_idx,
            tab_idx: idx,
        });
        ui.close();
    }
    if ui
        .add_enabled(tab_count > 1, egui::Button::new(tr.tab_close_others))
        .clicked()
    {
        actions.push(UiAction::CloseOtherTabsInWorkspace {
            ws_idx,
            keep_idx: idx,
        });
        ui.close();
    }
    if ui
        .add_enabled(idx + 1 < tab_count, egui::Button::new(tr.tab_close_right))
        .clicked()
    {
        actions.push(UiAction::CloseTabsToRightInWorkspace { ws_idx, idx });
        ui.close();
    }
}

fn draw_status_dot(
    ctx: &Context,
    painter: &egui::Painter,
    center: egui::Pos2,
    state: AgentState,
    unread: bool,
    exited: bool,
    p: &FluentPalette,
) {
    if exited || state == AgentState::Error {
        let col = if exited {
            Color32::from_rgb(232, 197, 116)
        } else {
            p.toast_err
        };
        painter.circle_filled(center, 3.3, col);
        return;
    }

    match state {
        AgentState::Running => {
            let t = ctx.input(|i| i.time);
            let pulse = (t * 4.2).sin() as f32 * 0.5 + 0.5;
            let halo_alpha = (32.0 + pulse * 58.0) as u8;
            let halo = Color32::from_rgba_unmultiplied(
                p.accent.r(),
                p.accent.g(),
                p.accent.b(),
                halo_alpha,
            );
            painter.circle_filled(center, 5.2 + pulse * 1.4, halo);
            painter.circle_filled(center, 3.2, p.accent);
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        AgentState::WaitingApproval => {
            let amber = Color32::from_rgb(238, 179, 72);
            painter.circle_filled(
                center,
                5.8,
                Color32::from_rgba_unmultiplied(amber.r(), amber.g(), amber.b(), 64),
            );
            painter.circle_filled(center, 3.3, amber);
        }
        AgentState::Completed if unread => {
            let green = p.toast_fg;
            painter.circle_filled(
                center,
                5.6,
                Color32::from_rgba_unmultiplied(green.r(), green.g(), green.b(), 58),
            );
            painter.circle_filled(center, 3.3, green);
        }
        AgentState::Completed => {
            painter.circle_filled(center, 2.8, p.toast_fg.linear_multiply(0.65));
        }
        AgentState::Idle => {
            painter.circle_filled(center, 2.6, p.text_muted.linear_multiply(0.75));
        }
        AgentState::Error => {}
    }
}

fn truncate_to_width(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    max_w: f32,
) -> String {
    if text.is_empty() || max_w <= 8.0 {
        return String::new();
    }
    let full = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
    if full.size().x <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    let mut best = String::from("…");
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        let galley = painter.layout_no_wrap(candidate.clone(), font.clone(), Color32::WHITE);
        if galley.size().x <= max_w {
            best = candidate;
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    best
}

fn icon_button(
    ui: &mut Ui,
    tooltip: &str,
    p: &FluentPalette,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), p.surface_card_hover);
    }
    draw(
        ui.painter(),
        rect.center(),
        if resp.hovered() {
            p.text_primary
        } else {
            p.text_muted
        },
    );
    resp.on_hover_text(tooltip).clicked()
}

struct PaletteItem {
    category: &'static str,
    label: &'static str,
    shortcut: &'static str,
    cmd: PaletteCmd,
}

fn all_palette_items() -> Vec<PaletteItem> {
    vec![
        PaletteItem { category: "Workspace", label: "New Workspace", shortcut: "Ctrl+Shift+N", cmd: PaletteCmd::NewWorkspace },
        PaletteItem { category: "Workspace", label: "Edit Current Workspace", shortcut: "", cmd: PaletteCmd::EditCurrentWorkspace },
        PaletteItem { category: "Workspace", label: "Launch Workspace Template", shortcut: "", cmd: PaletteCmd::LaunchWorkspaceTemplate },
        PaletteItem { category: "Workspace", label: "Save Current Tabs as Template", shortcut: "", cmd: PaletteCmd::SaveWorkspaceTemplate },
        PaletteItem { category: "Workspace", label: "Close All Terminals (Dormant)", shortcut: "", cmd: PaletteCmd::CloseAllTabsInWorkspace },
        PaletteItem { category: "Tab", label: "New Tab", shortcut: "Ctrl+Shift+T", cmd: PaletteCmd::NewTab },
        PaletteItem { category: "Tab", label: "Duplicate Tab", shortcut: "", cmd: PaletteCmd::DuplicateTab },
        PaletteItem { category: "Tab", label: "Close Tab", shortcut: "Ctrl+Shift+W", cmd: PaletteCmd::CloseTab },
        PaletteItem { category: "Terminal", label: "Find in Terminal", shortcut: "Ctrl+Shift+F", cmd: PaletteCmd::Find },
        PaletteItem { category: "Terminal", label: "Clear Terminal", shortcut: "", cmd: PaletteCmd::ClearTerminal },
        PaletteItem { category: "Terminal", label: "Jump to Bottom", shortcut: "", cmd: PaletteCmd::JumpToBottom },
        PaletteItem { category: "Edit", label: "Copy", shortcut: "Ctrl+Shift+C", cmd: PaletteCmd::CopySelection },
        PaletteItem { category: "Edit", label: "Paste", shortcut: "Ctrl+V", cmd: PaletteCmd::PasteClipboard },
        PaletteItem { category: "View", label: "Toggle Workspace Sidebar", shortcut: "Ctrl+B", cmd: PaletteCmd::ToggleSidebar },
        PaletteItem { category: "View", label: "Settings & Themes", shortcut: "Ctrl+,", cmd: PaletteCmd::OpenSettings },
        PaletteItem { category: "View", label: "Cycle Backdrop Material", shortcut: "", cmd: PaletteCmd::CycleBackdrop },
        PaletteItem { category: "View", label: "Zoom In", shortcut: "Ctrl+=", cmd: PaletteCmd::ZoomIn },
        PaletteItem { category: "View", label: "Zoom Out", shortcut: "Ctrl+-", cmd: PaletteCmd::ZoomOut },
        PaletteItem { category: "View", label: "Reset Zoom", shortcut: "Ctrl+0", cmd: PaletteCmd::ZoomReset },
        PaletteItem { category: "Theme", label: "Obsidian (Default)", shortcut: "", cmd: PaletteCmd::ApplyThemeObsidian },
        PaletteItem { category: "Theme", label: "Windows Charcoal", shortcut: "", cmd: PaletteCmd::ApplyThemeCharcoal },
        PaletteItem { category: "Theme", label: "Campbell (Windows Terminal)", shortcut: "", cmd: PaletteCmd::ApplyThemeCampbell },
        PaletteItem { category: "Theme", label: "One Half Dark", shortcut: "", cmd: PaletteCmd::ApplyThemeOneHalf },
        PaletteItem { category: "Theme", label: "Windows Light", shortcut: "", cmd: PaletteCmd::ApplyThemeLight },
        PaletteItem { category: "Language", label: "Auto (System)", shortcut: "", cmd: PaletteCmd::SetLanguageAuto },
        PaletteItem { category: "Language", label: "简体中文", shortcut: "", cmd: PaletteCmd::SetLanguageZhCn },
        PaletteItem { category: "Language", label: "English", shortcut: "", cmd: PaletteCmd::SetLanguageEnUs },
    ]
}

fn filtered_palette_items(query: &str) -> Vec<PaletteItem> {
    let q = query.trim().to_ascii_lowercase();
    let all = all_palette_items();
    if q.is_empty() {
        return all;
    }
    all.into_iter()
        .filter(|it| {
            it.label.to_ascii_lowercase().contains(&q)
                || it.category.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn truncate_path(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let tail: String = s.chars().skip(count - max_chars + 1).collect();
    format!("…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use aeterm_core::{PaneId, Tab};
    use egui::{Event, PointerButton, Pos2, RawInput};

    fn run_chrome_frame_opts(
        ctx: &Context,
        state: &mut UiState,
        workspaces: &[Workspace],
        theme: &ThemeConfig,
        pointer: Option<Pos2>,
        show_sidebar: bool,
        pending_workspace_tabs: &[usize],
    ) -> UiFrameOutput {
        let mut raw = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(1280.0, 780.0),
            )),
            ..Default::default()
        };
        if let Some(pos) = pointer {
            raw.events.push(Event::PointerMoved(pos));
            raw.events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let workspace_tabs_meta: Vec<Vec<TabDisplayMeta>> = workspaces
            .iter()
            .map(|w| {
                w.tabs
                    .iter()
                    .map(|t| TabDisplayMeta {
                        display_title: t.display_title().to_string(),
                        subtitle: "pwsh · aeterm".to_string(),
                        shell_kind: ShellKind::Pwsh,
                        is_agent: false,
                        agent_state: AgentState::Idle,
                        unread_attention: false,
                        exited: false,
                        can_rename: true,
                        has_custom_title: t.custom_title.is_some(),
                    })
                    .collect()
            })
            .collect();
        let mut out = None;
        let full = ctx.run_ui(raw, |ui| {
            out = Some(draw_chrome(
                ui,
                state,
                UiFrameInput {
                    workspaces,
                    active_workspace: 0,
                    shells: &[],
                    available_mono_fonts: &[],
                    show_sidebar,
                    sidebar_width: 236.0,
                    backdrop: BackdropMode::MicaAlt,
                    background_opacity: 0.98,
                    restore_snapshot: true,
                    maximized: false,
                    active_shell_kind: ShellKind::Pwsh,
                    workspace_tabs_meta: &workspace_tabs_meta,
                    pending_workspace_tabs,
                    active_cwd: r"C:\Projects\aeterm",
                    active_display_offset: 0,
                    config_path: r"C:\Users\demo\config.toml",
                    theme,
                    font_family: "Cascadia Mono",
                    font_size: 15.0,
                    base_font_size: 15.0,
                    line_height: 1.18,
                    padding_x: 18.0,
                    padding_y: 14.0,
                    cursor_style: CursorStyleConfig::Beam,
                    cursor_blink: true,
                    has_selection: false,
                    copy_on_select: false,
                    agy_hook_status: HookInstallStatus::NotInstalled,
                    codex_hook_status: HookInstallStatus::NotInstalled,
                    language: LanguageConfig::Auto,
                    locale: UiLocale::EnUs,
                },
            ));
        });
        full.drop_without_applying_deltas();
        out.expect("ui output")
    }

    fn run_chrome_frame(
        ctx: &Context,
        state: &mut UiState,
        workspaces: &[Workspace],
        theme: &ThemeConfig,
        pointer: Option<Pos2>,
    ) -> UiFrameOutput {
        let pending = vec![0usize; workspaces.len()];
        run_chrome_frame_opts(ctx, state, workspaces, theme, pointer, true, &pending)
    }

    #[test]
    fn pointer_over_terminal_viewport_passes_through_egui() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());
        let mut state = UiState::default();
        let theme = ThemeConfig::obsidian();
        let workspaces = vec![Workspace::new(
            "aeterm",
            PathBuf::from(r"C:\Projects\aeterm"),
            Tab::new("pwsh", PaneId::new()),
        )];

        // Frame 1 establishes panel layout and root_ui_available_rect.
        let layout = run_chrome_frame(&ctx, &mut state, &workspaces, &theme, None);
        let vp = layout.terminal_viewport_logical;
        assert!(vp.x >= 230.0, "terminal viewport starts right of sidebar");
        assert!(vp.y >= 39.0, "terminal viewport starts below topbar");
        assert!(vp.height >= 735.0, "terminal fills to bottom with no status bar");

        let term_center = Pos2::new(vp.x + vp.width * 0.5, vp.y + vp.height * 0.5);
        let out = run_chrome_frame(&ctx, &mut state, &workspaces, &theme, Some(term_center));
        assert!(
            !ctx.is_pointer_over_egui(),
            "terminal center should not be covered by egui"
        );
        assert!(
            !ctx.egui_wants_pointer_input(),
            "egui must not swallow pointer events in terminal center"
        );
        assert!(!out.egui_wants_pointer);

        // Topbar
        run_chrome_frame(
            &ctx,
            &mut state,
            &workspaces,
            &theme,
            Some(Pos2::new(360.0, 18.0)),
        );
        assert!(ctx.is_pointer_over_egui(), "topbar should hit egui");

        // Sidebar
        run_chrome_frame(
            &ctx,
            &mut state,
            &workspaces,
            &theme,
            Some(Pos2::new(60.0, 200.0)),
        );
        assert!(ctx.is_pointer_over_egui(), "sidebar should hit egui");

        // Open context menu
        state.context_menu_pos = Some(term_center);
        run_chrome_frame(&ctx, &mut state, &workspaces, &theme, None);
        run_chrome_frame(
            &ctx,
            &mut state,
            &workspaces,
            &theme,
            Some(Pos2::new(term_center.x + 20.0, term_center.y + 20.0)),
        );
        assert!(ctx.is_pointer_over_egui(), "open context menu should hit egui");
    }

    #[test]
    fn many_tabs_do_not_overflow_topbar_and_preserve_viewport() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());
        let mut state = UiState::default();
        let theme = ThemeConfig::obsidian();
        let mut ws = Workspace::new(
            "aeterm",
            PathBuf::from(r"C:\Projects\aeterm"),
            Tab::new("pwsh-0", PaneId::new()),
        );
        for i in 1..15 {
            ws.push_tab(Tab::new(format!("pwsh-{i}"), PaneId::new()));
        }
        let workspaces = vec![ws];

        let layout = run_chrome_frame(&ctx, &mut state, &workspaces, &theme, None);
        let vp = layout.terminal_viewport_logical;
        assert!(vp.width > 900.0 && vp.height > 700.0);

        let term_center = Pos2::new(vp.x + vp.width * 0.5, vp.y + vp.height * 0.5);
        run_chrome_frame(&ctx, &mut state, &workspaces, &theme, Some(term_center));
        // Collapsed sidebar falls back to top tab strip and still preserves viewport.
        let layout_collapsed = run_chrome_frame_opts(
            &ctx,
            &mut state,
            &workspaces,
            &theme,
            None,
            false,
            &[0],
        );
        let vpc = layout_collapsed.terminal_viewport_logical;
        assert!(vpc.x < 1.0 && vpc.width > 1200.0 && vpc.height > 700.0);
        let term_center_c = Pos2::new(vpc.x + vpc.width * 0.5, vpc.y + vpc.height * 0.5);
        run_chrome_frame_opts(
            &ctx,
            &mut state,
            &workspaces,
            &theme,
            Some(term_center_c),
            false,
            &[0],
        );
        assert!(
            !ctx.is_pointer_over_egui(),
            "collapsed-sidebar topbar tabs must not swallow terminal viewport"
        );
    }

    #[test]
    fn dormant_workspace_renders_guide_and_preserves_viewport_rect() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());
        let mut state = UiState::default();
        let theme = ThemeConfig::obsidian();
        let mut ws = Workspace::new_dormant("api-server", PathBuf::from(r"C:\Projects\api-server"));
        ws.profile = WorkspaceProfile {
            default_shell: Some("pwsh".into()),
            env: vec![("RUST_LOG".into(), "info".into())],
            init_command: Some("echo ready".into()),
        };
        ws.launch_template = vec![LaunchTabSpec {
            title: Some("Agent".into()),
            shell_id: Some("pwsh".into()),
            cwd: None,
            command: Some("agy".into()),
        }];

        let out_open =
            run_chrome_frame_opts(&ctx, &mut state, &[ws.clone()], &theme, None, true, &[0]);
        assert!(out_open.terminal_viewport_logical.x >= 230.0);
        assert!(out_open.terminal_viewport_logical.height > 700.0);
        assert!(!out_open.egui_wants_keyboard);

        let out_collapsed =
            run_chrome_frame_opts(&ctx, &mut state, &[ws], &theme, None, false, &[0]);
        assert!(out_collapsed.terminal_viewport_logical.x < 1.0);
        assert!(out_collapsed.terminal_viewport_logical.width > 1200.0);
    }

    #[test]
    fn editing_workspace_modal_claims_keyboard_focus() {
        let mut state = UiState::default();
        assert!(!state.any_modal_open());
        state.editing_workspace = Some(EditWorkspaceState {
            ws_idx: 0,
            name: "aeterm".into(),
            root_dir: r"C:\Projects\aeterm".into(),
            default_shell: None,
            env_rows: Vec::new(),
            init_command: String::new(),
            template_rows: Vec::new(),
            error: None,
            focus_pending: false,
        });
        assert!(state.any_modal_open());
    }

    #[test]
    fn multiple_expanded_and_collapsed_workspaces_preserve_viewport() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());
        let mut state = UiState::default();
        let theme = ThemeConfig::obsidian();

        let mut ws1 = Workspace::new(
            "aeterm",
            PathBuf::from(r"C:\Projects\aeterm"),
            Tab::new("左侧工具区优化", PaneId::new()),
        );
        ws1.push_tab(Tab::new("Fix IME cursor", PaneId::new()));

        let mut ws2 = Workspace::new(
            "api-server",
            PathBuf::from(r"C:\Projects\api-server"),
            Tab::new("Auth middleware", PaneId::new()),
        );
        ws2.push_tab(Tab::new("cargo test", PaneId::new()));

        let layout_expanded =
            run_chrome_frame(&ctx, &mut state, &[ws1.clone(), ws2.clone()], &theme, None);
        assert!(layout_expanded.terminal_viewport_logical.x >= 230.0);
        assert!(layout_expanded.terminal_viewport_logical.width > 900.0);

        ws2.collapsed = true;
        let layout_collapsed =
            run_chrome_frame(&ctx, &mut state, &[ws1, ws2], &theme, None);
        assert_eq!(
            layout_expanded.terminal_viewport_logical,
            layout_collapsed.terminal_viewport_logical
        );
    }

    #[test]
    fn inline_rename_event_resolution_and_empty_boundaries() {
        // Escape must cancel even when egui simultaneously reports lost_focus.
        assert_eq!(
            resolve_inline_rename_event(true, false, true),
            InlineRenameResult::Cancel
        );
        assert_eq!(
            resolve_inline_rename_event(true, true, true),
            InlineRenameResult::Cancel
        );
        // Enter and click-away lost_focus both commit changes.
        assert_eq!(
            resolve_inline_rename_event(false, true, false),
            InlineRenameResult::Commit
        );
        assert_eq!(
            resolve_inline_rename_event(false, false, true),
            InlineRenameResult::Commit
        );
        assert_eq!(
            resolve_inline_rename_event(false, false, false),
            InlineRenameResult::Editing
        );

        // Trimming and empty semantics: None preserves ws name / resets tab auto-title.
        assert_eq!(resolve_ws_rename("  api-server  "), Some("api-server".into()));
        assert_eq!(resolve_ws_rename("   "), None);
        assert_eq!(resolve_tab_rename("  Fix IME  "), Some("Fix IME".into()));
        assert_eq!(resolve_tab_rename(""), None);
    }

    #[test]
    fn stray_button_focus_is_surrendered_when_no_egui_kb_surface_open() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());
        let mut state = UiState::default();
        let theme = ThemeConfig::obsidian();
        let workspaces = vec![Workspace::new(
            "aeterm",
            PathBuf::from(r"C:\Projects\aeterm"),
            Tab::new("pwsh", PaneId::new()),
        )];

        // Frame 1 registers widgets and allocates IDs.
        let _ = run_chrome_frame(&ctx, &mut state, &workspaces, &theme, None);
        // Simulate stray focus landing on a non-TextEdit button (e.g. from Tab/Arrow).
        ctx.memory_mut(|m| m.request_focus(Id::unique("sidebar_collapse_btn")));
        let out = run_chrome_frame(&ctx, &mut state, &workspaces, &theme, None);
        assert!(!out.egui_wants_keyboard);
        assert!(
            ctx.memory(|m| m.focused()).is_none(),
            "stray non-TextEdit focus should be surrendered back to terminal"
        );
    }
}

use crate::icons;
use aeterm_core::{
    sanitize_dir_path, BackdropMode, CursorStyleConfig, Rect, ShellKind, ShellProfile,
    SplitDirection, ThemeConfig, Workspace,
};
use egui::{
    Align, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Id,
    Key, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2,
};
use std::path::PathBuf;
use std::sync::Arc;

pub const TOP_BAR_HEIGHT: f32 = 40.0;
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
const CAPTION_BTN_WIDTH: f32 = 46.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCmd {
    NewWorkspace,
    NewTab,
    ClosePane,
    SplitRight,
    SplitDown,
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
    ApplyThemeCharcoal,
    ApplyThemeCampbell,
    ApplyThemeOneHalf,
    ApplyThemeLight,
}

#[derive(Debug, Clone)]
pub enum UiAction {
    ToggleSidebar,
    SelectWorkspace(usize),
    BrowseWorkspaceDir,
    CreateWorkspace {
        name: String,
        root_dir: PathBuf,
        create_dir_if_missing: bool,
    },
    RenameWorkspace { idx: usize, name: String },
    DeleteWorkspace(usize),
    OpenInExplorer(PathBuf),
    SelectTab(usize),
    CloseTab(usize),
    RenameTab { idx: usize, title: Option<String> },
    NewTab(Option<String>),
    SplitFocused(SplitDirection),
    CycleBackdrop,
    OpenFind,
    SearchQueryChanged { query: String, case_sensitive: bool },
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
    UpdatePadding { x: f32, y: f32 },
    SetCursorStyle(CursorStyleConfig),
    ToggleCursorBlink,
    ToggleCopyOnSelect,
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

#[derive(Clone, Copy)]
pub struct FluentPalette {
    pub is_light: bool,
    pub titlebar_bg: Color32,
    pub tab_active_bg: Color32,
    pub tab_hover_bg: Color32,
    pub sidebar_bg: Color32,
    pub card_bg: Color32,
    pub card_active_bg: Color32,
    pub overlay_bg: Color32,
    pub statusbar_bg: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub close_hover_red: Color32,
    pub keycap_bg: Color32,
    pub toast_fg: Color32,
}

impl FluentPalette {
    pub fn from_theme(theme: &ThemeConfig) -> Self {
        let [br, bg, bb] = theme.background_rgb();
        let term_bg = Color32::from_rgb(br, bg, bb);
        let is_light = theme.is_light();

        if is_light {
            Self {
                is_light: true,
                titlebar_bg: Color32::from_rgb(238, 240, 244),
                tab_active_bg: term_bg,
                tab_hover_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 14),
                sidebar_bg: Color32::from_rgb(243, 244, 247),
                card_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 6),
                card_active_bg: Color32::from_rgba_unmultiplied(0, 95, 184, 24),
                overlay_bg: Color32::from_rgb(252, 252, 253),
                statusbar_bg: Color32::from_rgb(238, 240, 244),
                border: Color32::from_rgba_unmultiplied(0, 0, 0, 28),
                text_primary: Color32::from_rgb(28, 28, 30),
                text_muted: Color32::from_rgb(96, 98, 108),
                accent: Color32::from_rgb(0, 95, 184),
                close_hover_red: Color32::from_rgb(196, 43, 28),
                keycap_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 14),
                toast_fg: Color32::from_rgb(16, 124, 16),
            }
        } else {
            // Subtle darker header chrome so active tab seamlessly lifts into term_bg.
            let chrome = Color32::from_rgb(
                br.saturating_sub(10).max(8),
                bg.saturating_sub(10).max(8),
                bb.saturating_sub(10).max(8),
            );
            let side = Color32::from_rgb(
                br.saturating_sub(6).max(12),
                bg.saturating_sub(6).max(12),
                bb.saturating_sub(6).max(12),
            );
            Self {
                is_light: false,
                titlebar_bg: chrome,
                tab_active_bg: term_bg,
                tab_hover_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                sidebar_bg: side,
                card_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 8),
                card_active_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                overlay_bg: Color32::from_rgb(30, 30, 32),
                statusbar_bg: chrome,
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                text_primary: Color32::from_rgb(236, 236, 238),
                text_muted: Color32::from_rgb(154, 158, 168),
                accent: Color32::from_rgb(0, 120, 212),
                close_hover_red: Color32::from_rgb(196, 43, 28),
                keycap_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                toast_fg: Color32::from_rgb(134, 217, 134),
            }
        }
    }
}

#[derive(Default)]
pub struct UiState {
    pub show_new_workspace: bool,
    pub new_ws_focus_pending: bool,
    pub new_ws_name: String,
    pub new_ws_name_edited: bool,
    pub new_ws_dir: String,
    pub new_ws_error: Option<String>,
    pub renaming_tab: Option<(usize, String)>,
    pub renaming_ws: Option<(usize, String)>,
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
    pub status_toast: Option<(String, std::time::Instant)>,
    pub zoom_hud: Option<(f32, f32, std::time::Instant)>,
    pub last_theme_key: String,
    pub context_menu_pos: Option<egui::Pos2>,
}

impl UiState {
    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), std::time::Instant::now()));
    }

    pub fn show_zoom_hud(&mut self, font_size: f32, base_size: f32) {
        self.zoom_hud = Some((font_size, base_size, std::time::Instant::now()));
    }

    pub fn any_modal_open(&self) -> bool {
        self.show_palette || self.show_new_workspace || self.renaming_tab.is_some() || self.renaming_ws.is_some()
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
    pub maximized: bool,
    pub active_shell_name: &'a str,
    pub active_shell_kind: ShellKind,
    pub tab_shell_kinds: &'a [ShellKind],
    pub active_cwd: &'a str,
    pub active_dims: (usize, usize),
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
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.selection.bg_fill = p.accent.linear_multiply(0.32);
    visuals.widgets.inactive.bg_fill = p.card_bg;
    visuals.widgets.hovered.bg_fill = p.tab_hover_bg;
    visuals.widgets.active.bg_fill = p.accent.linear_multiply(0.35);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.override_text_color = Some(p.text_primary);
    ctx.set_visuals(visuals);
}

fn shell_badge(kind: ShellKind) -> (&'static str, Color32) {
    match kind {
        ShellKind::Pwsh => ("PS", Color32::from_rgb(76, 152, 240)),
        ShellKind::WindowsPowerShell => ("PS", Color32::from_rgb(94, 138, 212)),
        ShellKind::Cmd => (">_", Color32::from_rgb(176, 180, 190)),
        ShellKind::GitBash => ("git", Color32::from_rgb(235, 118, 76)),
        ShellKind::Wsl => ("WSL", Color32::from_rgb(230, 174, 72)),
        ShellKind::Custom => ("$", Color32::from_rgb(154, 198, 128)),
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

    // ─── Top Windows 11 Native Connected Tab Strip ───────────────────────────
    egui::Panel::top("aeterm_topbar")
        .exact_size(TOP_BAR_HEIGHT)
        .frame(
            Frame::NONE
                .fill(p.titlebar_bg)
                .inner_margin(Margin::ZERO),
        )
        .show(ui, |ui| {
            let full_rect = ui.max_rect();
            // Bottom hairline under the tab row (painted first; active tab covers its own span).
            ui.painter().line_segment(
                [
                    egui::pos2(full_rect.min.x, full_rect.max.y - 0.5),
                    egui::pos2(full_rect.max.x, full_rect.max.y - 0.5),
                ],
                Stroke::new(1.0, p.border),
            );

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                // Sidebar toggle button
                let (sb_rect, sb_resp) =
                    ui.allocate_exact_size(Vec2::new(40.0, TOP_BAR_HEIGHT), Sense::click());
                if sb_resp.hovered() {
                    ui.painter().rect_filled(sb_rect, 0.0, p.tab_hover_bg);
                }
                icons::draw_sidebar_toggle(
                    ui.painter(),
                    sb_rect.center(),
                    if input.show_sidebar {
                        p.text_primary
                    } else {
                        p.text_muted
                    },
                    input.show_sidebar,
                );
                if sb_resp
                    .on_hover_text("Toggle workspace sidebar (Ctrl+B)")
                    .clicked()
                {
                    actions.push(UiAction::ToggleSidebar);
                }

                // Connected tabs
                if let Some(ws) = input.workspaces.get(input.active_workspace) {
                    let avail_for_tabs = (ui.available_width() - 250.0).max(160.0);
                    let tab_w = (avail_for_tabs / ws.tabs.len().max(1) as f32).clamp(112.0, 220.0);

                    for (idx, tab) in ws.tabs.iter().enumerate() {
                        let is_active = idx == ws.active_tab;
                        let tab_h = if is_active {
                            TOP_BAR_HEIGHT - 5.0
                        } else {
                            TOP_BAR_HEIGHT - 8.0
                        };
                        let (slot_rect, _) =
                            ui.allocate_exact_size(Vec2::new(tab_w, TOP_BAR_HEIGHT), Sense::hover());
                        let tab_rect = egui::Rect::from_min_max(
                            egui::pos2(slot_rect.min.x + 2.0, slot_rect.max.y - tab_h),
                            egui::pos2(slot_rect.max.x - 1.0, slot_rect.max.y),
                        );
                        let resp = ui.interact(
                            tab_rect,
                            ui.scope_id().with(("tab_item", idx)),
                            Sense::click(),
                        );

                        if is_active {
                            let cr = CornerRadius {
                                nw: 8,
                                ne: 8,
                                sw: 0,
                                se: 0,
                            };
                            ui.painter().rect_filled(tab_rect, cr, p.tab_active_bg);
                            ui.painter().rect_stroke(
                                tab_rect,
                                cr,
                                Stroke::new(1.0, p.border),
                                egui::StrokeKind::Inside,
                            );
                            // Paint over the bottom seam so the active tab connects smoothly.
                            let seam = egui::Rect::from_min_max(
                                egui::pos2(tab_rect.min.x + 1.0, tab_rect.max.y - 2.0),
                                egui::pos2(tab_rect.max.x - 1.0, tab_rect.max.y + 1.0),
                            );
                            ui.painter().rect_filled(seam, 0.0, p.tab_active_bg);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(
                                tab_rect.shrink2(Vec2::new(1.0, 2.0)),
                                CornerRadius::same(6),
                                p.tab_hover_bg,
                            );
                        } else if idx + 1 < ws.tabs.len() && idx + 1 != ws.active_tab {
                            ui.painter().line_segment(
                                [
                                    egui::pos2(slot_rect.max.x - 0.5, slot_rect.min.y + 12.0),
                                    egui::pos2(slot_rect.max.x - 0.5, slot_rect.max.y - 12.0),
                                ],
                                Stroke::new(1.0, p.border),
                            );
                        }

                        // Shell badge (per-tab kind)
                        let tab_kind = input
                            .tab_shell_kinds
                            .get(idx)
                            .copied()
                            .unwrap_or(input.active_shell_kind);
                        let (badge, badge_col) = shell_badge(tab_kind);
                        let badge_pos = egui::pos2(tab_rect.min.x + 12.0, tab_rect.center().y);
                        ui.painter().text(
                            badge_pos,
                            egui::Align2::LEFT_CENTER,
                            badge,
                            egui::FontId::proportional(10.5),
                            if is_active { badge_col } else { p.text_muted },
                        );

                        // Close button hitbox on tab right edge
                        let close_rect = egui::Rect::from_center_size(
                            egui::pos2(tab_rect.max.x - 16.0, tab_rect.center().y),
                            Vec2::splat(20.0),
                        );
                        let show_close = ws.tabs.len() > 1 && (is_active || resp.hovered());
                        let mut close_clicked = false;
                        if show_close {
                            let c_resp = ui.interact(
                                close_rect,
                                ui.scope_id().with(("tab_close", idx)),
                                Sense::click(),
                            );
                            if c_resp.hovered() {
                                ui.painter().rect_filled(
                                    close_rect,
                                    CornerRadius::same(4),
                                    p.tab_hover_bg,
                                );
                            }
                            icons::draw_close(
                                ui.painter(),
                                close_rect.center(),
                                if c_resp.hovered() {
                                    p.text_primary
                                } else {
                                    p.text_muted
                                },
                                3.6,
                            );
                            close_clicked = c_resp.clicked();
                        }

                        // Title or inline rename input
                        let title_rect = egui::Rect::from_min_max(
                            egui::pos2(tab_rect.min.x + 32.0, tab_rect.min.y + 4.0),
                            egui::pos2(close_rect.min.x - 4.0, tab_rect.max.y - 4.0),
                        );
                        let is_renaming = state.renaming_tab.as_ref().is_some_and(|(i, _)| *i == idx);
                        if is_renaming {
                            if let Some((_, ref mut buf)) = state.renaming_tab {
                                let te_resp = ui.put(
                                    title_rect,
                                    egui::TextEdit::singleline(buf).desired_width(title_rect.width()),
                                );
                                te_resp.request_focus();
                                if ui.input(|i| i.key_pressed(Key::Enter)) {
                                    let trimmed = buf.trim().to_string();
                                    actions.push(UiAction::RenameTab {
                                        idx,
                                        title: (!trimmed.is_empty()).then_some(trimmed),
                                    });
                                    state.renaming_tab = None;
                                } else if ui.input(|i| i.key_pressed(Key::Escape))
                                    || te_resp.lost_focus()
                                {
                                    state.renaming_tab = None;
                                }
                            }
                        } else {
                            let label_text = truncate_label(tab.display_title(), 22);
                            ui.painter().text(
                                egui::pos2(title_rect.min.x, tab_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                label_text,
                                egui::FontId::proportional(12.5),
                                if is_active {
                                    p.text_primary
                                } else {
                                    p.text_muted
                                },
                            );
                        }

                        if close_clicked || (resp.middle_clicked() && ws.tabs.len() > 1) {
                            actions.push(UiAction::CloseTab(idx));
                        } else if resp.double_clicked() && !is_renaming {
                            state.renaming_tab = Some((idx, tab.display_title().to_string()));
                        } else if resp.clicked() && !is_renaming {
                            actions.push(UiAction::SelectTab(idx));
                        }
                    }
                }

                // Connected Windows Terminal `[ + | ▾ ]` split-button (vertically centered)
                ui.add_space(6.0);
                let (plus_slot, _) =
                    ui.allocate_exact_size(Vec2::new(28.0, TOP_BAR_HEIGHT), Sense::hover());
                let plus_rect = egui::Rect::from_center_size(
                    plus_slot.center(),
                    Vec2::new(28.0, 26.0),
                );
                let plus_resp =
                    ui.interact(plus_rect, ui.scope_id().with("new_tab_plus"), Sense::click());
                if plus_resp.hovered() {
                    ui.painter().rect_filled(
                        plus_rect,
                        CornerRadius {
                            nw: 5,
                            ne: 0,
                            sw: 5,
                            se: 0,
                        },
                        p.tab_hover_bg,
                    );
                }
                icons::draw_plus(ui.painter(), plus_rect.center(), p.text_primary, 4.5);
                if plus_resp.on_hover_text("New tab (Ctrl+Shift+T)").clicked() {
                    actions.push(UiAction::NewTab(None));
                }

                let (drop_rect, _) =
                    ui.allocate_exact_size(Vec2::new(22.0, TOP_BAR_HEIGHT), Sense::hover());
                let btn_rect = egui::Rect::from_center_size(
                    drop_rect.center(),
                    Vec2::new(22.0, 26.0),
                );
                let drop_id = ui.scope_id().with("shell_dropdown");
                let drop_resp = ui.interact(btn_rect, drop_id, Sense::click());
                if drop_resp.hovered() {
                    ui.painter().rect_filled(
                        btn_rect,
                        CornerRadius {
                            nw: 0,
                            ne: 5,
                            sw: 0,
                            se: 5,
                        },
                        p.tab_hover_bg,
                    );
                }
                icons::draw_chevron_down(ui.painter(), btn_rect.center(), p.text_muted);

                egui::Popup::menu(&drop_resp)
                    .id(drop_id.with("popup"))
                    .show(|ui| {
                        ui.set_min_width(190.0);
                        ui.label(RichText::new("Profiles").small().color(p.text_muted));
                        ui.separator();
                        for shell in input.shells {
                            let (badge, col) = shell_badge(shell.kind);
                            if ui
                                .button(format!("[{badge}]  {}", shell.name))
                                .on_hover_text(&shell.program)
                                .clicked()
                            {
                                let _ = col;
                                actions.push(UiAction::NewTab(Some(shell.id.clone())));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button("Command Palette   Ctrl+Shift+P").clicked() {
                            actions.push(UiAction::OpenPalette);
                            ui.close();
                        }
                        if ui.button("Settings   Ctrl+,").clicked() {
                            actions.push(UiAction::ToggleSettings);
                            ui.close();
                        }
                    });

                // Draggable empty titlebar area
                let right_reserve = CAPTION_BTN_WIDTH * 3.0 + 8.0;
                let drag_w = (ui.available_width() - right_reserve).max(16.0);
                let (drag_rect, _) =
                    ui.allocate_exact_size(Vec2::new(drag_w, TOP_BAR_HEIGHT), Sense::hover());
                let drag_resp = ui.interact(
                    drag_rect,
                    Id::unique("titlebar_drag"),
                    Sense::click_and_drag(),
                );
                if drag_resp.double_clicked() {
                    actions.push(UiAction::WindowToggleMaximize);
                } else if drag_resp.drag_started() {
                    actions.push(UiAction::WindowDrag);
                }

                // Right-aligned native Windows 11 caption buttons (46×40px)
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    let (c_rect, c_resp) = ui.allocate_exact_size(
                        Vec2::new(CAPTION_BTN_WIDTH, TOP_BAR_HEIGHT),
                        Sense::click(),
                    );
                    if c_resp.hovered() {
                        ui.painter().rect_filled(c_rect, 0.0, p.close_hover_red);
                    }
                    icons::draw_close(
                        ui.painter(),
                        c_rect.center(),
                        if c_resp.hovered() {
                            Color32::WHITE
                        } else {
                            p.text_primary
                        },
                        4.5,
                    );
                    if c_resp.on_hover_text("Close").clicked() {
                        actions.push(UiAction::WindowClose);
                    }

                    let (m_rect, m_resp) = ui.allocate_exact_size(
                        Vec2::new(CAPTION_BTN_WIDTH, TOP_BAR_HEIGHT),
                        Sense::click(),
                    );
                    if m_resp.hovered() {
                        ui.painter().rect_filled(m_rect, 0.0, p.tab_hover_bg);
                    }
                    if input.maximized {
                        icons::draw_restore(ui.painter(), m_rect.center(), p.text_primary);
                    } else {
                        icons::draw_maximize(ui.painter(), m_rect.center(), p.text_primary);
                    }
                    if m_resp.on_hover_text("Maximize / Restore").clicked() {
                        actions.push(UiAction::WindowToggleMaximize);
                    }

                    let (min_rect, min_resp) = ui.allocate_exact_size(
                        Vec2::new(CAPTION_BTN_WIDTH, TOP_BAR_HEIGHT),
                        Sense::click(),
                    );
                    if min_resp.hovered() {
                        ui.painter().rect_filled(min_rect, 0.0, p.tab_hover_bg);
                    }
                    icons::draw_minimize(ui.painter(), min_rect.center(), p.text_primary);
                    if min_resp.on_hover_text("Minimize").clicked() {
                        actions.push(UiAction::WindowMinimize);
                    }
                });
            });
        });

    // ─── Refined Status Bar ──────────────────────────────────────────────────
    egui::Panel::bottom("aeterm_statusbar")
        .exact_size(STATUS_BAR_HEIGHT)
        .frame(
            Frame::NONE
                .fill(p.statusbar_bg)
                .stroke(Stroke::new(1.0, p.border))
                .inner_margin(Margin::symmetric(12, 0)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let (badge, badge_col) = shell_badge(input.active_shell_kind);
                ui.label(RichText::new(badge).small().strong().color(badge_col));
                ui.label(RichText::new(input.active_shell_name).small().color(p.text_primary));
                ui.separator();

                let cwd_resp = ui.add(
                    egui::Button::new(
                        RichText::new(truncate_path(input.active_cwd, 60))
                            .small()
                            .color(p.text_muted),
                    )
                    .frame(false),
                );
                if cwd_resp.on_hover_text("Click to copy current directory").clicked() {
                    actions.push(UiAction::CopyCwd);
                }

                if input.active_display_offset > 0 {
                    ui.separator();
                    let pill = egui::Button::new(
                        RichText::new(format!("↓ {} lines · Jump to bottom", input.active_display_offset))
                            .small()
                            .color(p.accent),
                    )
                    .fill(p.accent.linear_multiply(0.16))
                    .corner_radius(CornerRadius::same(10));
                    if ui.add(pill).clicked() {
                        actions.push(UiAction::JumpToBottom);
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{}×{}", input.active_dims.0, input.active_dims.1))
                            .small()
                            .color(p.text_muted),
                    );
                    ui.separator();
                    let theme_btn = ui.add(
                        egui::Button::new(
                            RichText::new(&input.theme.name).small().color(p.text_muted),
                        )
                        .frame(false),
                    );
                    if theme_btn.on_hover_text("Open Settings & Themes (Ctrl+,)").clicked() {
                        actions.push(UiAction::ToggleSettings);
                    }

                    let zoom_pct = (input.font_size / input.base_font_size.max(1.0) * 100.0).round();
                    if (zoom_pct - 100.0).abs() >= 1.0 {
                        ui.separator();
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{zoom_pct:.0}%"))
                                        .small()
                                        .color(p.accent),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Click to reset zoom (Ctrl+0)")
                            .clicked()
                        {
                            actions.push(UiAction::ZoomReset);
                        }
                    }

                    if let Some((msg, at)) = &state.status_toast {
                        if at.elapsed().as_secs() < 3 {
                            ui.separator();
                            ui.label(RichText::new(msg).small().color(p.toast_fg));
                        }
                    }
                });
            });
        });

    // ─── Fluent NavigationView Left Workspace Sidebar ────────────────────────
    if input.show_sidebar {
        egui::Panel::left("aeterm_sidebar")
            .exact_size(input.sidebar_width)
            .frame(
                Frame::NONE
                    .fill(p.sidebar_bg)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(Margin::symmetric(8, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("WORKSPACES")
                            .size(10.5)
                            .strong()
                            .color(p.text_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (pr, presp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        if presp.hovered() {
                            ui.painter().rect_filled(pr, CornerRadius::same(4), p.tab_hover_bg);
                        }
                        icons::draw_plus(ui.painter(), pr.center(), p.text_primary, 4.0);
                        if presp.on_hover_text("New workspace (Ctrl+Shift+N)").clicked() {
                            state.show_new_workspace = true;
                            state.new_ws_focus_pending = true;
                            state.new_ws_name.clear();
                            state.new_ws_name_edited = false;
                            state.new_ws_error = None;
                            state.new_ws_dir = sanitize_dir_path(input.active_cwd)
                                .to_string_lossy()
                                .to_string();
                        }
                    });
                });
                ui.add_space(6.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height((ui.available_height() - 48.0).max(60.0))
                    .show(ui, |ui| {
                        for (idx, ws) in input.workspaces.iter().enumerate() {
                            let is_active = idx == input.active_workspace;
                            let card_resp = Frame::NONE
                                .fill(if is_active {
                                    p.card_active_bg
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin {
                                    left: 12,
                                    right: 8,
                                    top: 7,
                                    bottom: 7,
                                })
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let is_renaming =
                                        state.renaming_ws.as_ref().is_some_and(|(i, _)| *i == idx);
                                    if is_renaming {
                                        if let Some((_, ref mut buf)) = state.renaming_ws {
                                            let te = ui.add(
                                                egui::TextEdit::singleline(buf)
                                                    .desired_width(ui.available_width()),
                                            );
                                            te.request_focus();
                                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                                let name = buf.trim().to_string();
                                                if !name.is_empty() {
                                                    actions.push(UiAction::RenameWorkspace {
                                                        idx,
                                                        name,
                                                    });
                                                }
                                                state.renaming_ws = None;
                                            } else if ui.input(|i| i.key_pressed(Key::Escape))
                                                || te.lost_focus()
                                            {
                                                state.renaming_ws = None;
                                            }
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new(&ws.name)
                                                .size(13.0)
                                                .strong()
                                                .color(p.text_primary),
                                        );
                                    }
                                    ui.label(
                                        RichText::new(truncate_path(
                                            &ws.root_dir.to_string_lossy(),
                                            25,
                                        ))
                                        .size(11.0)
                                        .color(p.text_muted),
                                    );
                                    let tab_n = ws.tabs.len();
                                    let pane_n = ws.total_panes();
                                    ui.label(
                                        RichText::new(format!(
                                            "{tab_n} {} · {pane_n} {}",
                                            if tab_n == 1 { "tab" } else { "tabs" },
                                            if pane_n == 1 { "pane" } else { "panes" }
                                        ))
                                        .size(10.5)
                                        .color(p.text_muted.linear_multiply(0.8)),
                                    );
                                })
                                .response;

                            // WinUI 3 vertical accent pill for active workspace
                            if is_active {
                                let pill_rect = egui::Rect::from_center_size(
                                    egui::pos2(card_resp.rect.min.x + 3.5, card_resp.rect.center().y),
                                    Vec2::new(3.0, 22.0),
                                );
                                ui.painter()
                                    .rect_filled(pill_rect, CornerRadius::same(2), p.accent);
                            }

                            let interact = ui.interact(
                                card_resp.rect,
                                ui.scope_id().with(("ws_card", idx)),
                                Sense::click(),
                            );
                            if !is_active && interact.hovered() {
                                ui.painter().rect_filled(
                                    card_resp.rect,
                                    CornerRadius::same(6),
                                    p.tab_hover_bg,
                                );
                            }
                            if interact.clicked() {
                                actions.push(UiAction::SelectWorkspace(idx));
                            }
                            interact.context_menu(|ui| {
                                if ui.button("Rename").clicked() {
                                    state.renaming_ws = Some((idx, ws.name.clone()));
                                    ui.close();
                                }
                                if ui.button("New Tab Here").clicked() {
                                    actions.push(UiAction::SelectWorkspace(idx));
                                    actions.push(UiAction::NewTab(None));
                                    ui.close();
                                }
                                if ui.button("Open in Explorer").clicked() {
                                    actions.push(UiAction::OpenInExplorer(ws.root_dir.clone()));
                                    ui.close();
                                }
                                if input.workspaces.len() > 1 {
                                    ui.separator();
                                    if ui.button("Remove Workspace").clicked() {
                                        actions.push(UiAction::DeleteWorkspace(idx));
                                        ui.close();
                                    }
                                }
                            });
                            ui.add_space(4.0);
                        }
                    });

                // Bottom crisp icon toolbar
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if icon_button(ui, "sb_split_h", "Split Right (Alt+Shift+D)", &p, icons::draw_split_h) {
                            actions.push(UiAction::SplitFocused(SplitDirection::Horizontal));
                        }
                        if icon_button(ui, "sb_split_v", "Split Down (Alt+Shift+-)", &p, icons::draw_split_v) {
                            actions.push(UiAction::SplitFocused(SplitDirection::Vertical));
                        }
                        if icon_button(ui, "sb_find", "Find (Ctrl+Shift+F)", &p, icons::draw_search) {
                            actions.push(UiAction::OpenFind);
                        }
                        if icon_button(ui, "sb_palette", "Command Palette (F2 / Ctrl+Shift+P)", &p, icons::draw_palette) {
                            actions.push(UiAction::OpenPalette);
                        }
                        if icon_button(ui, "sb_settings", "Settings & Themes (Ctrl+,)", &p, icons::draw_settings) {
                            actions.push(UiAction::ToggleSettings);
                        }
                    });
                    ui.add_space(4.0);
                    ui.separator();
                });
            });
    }

    // ─── Right Quick Settings & Theme Drawer (`Ctrl+,`) ──────────────────────
    if state.show_settings {
        egui::Panel::right("aeterm_settings")
            .exact_size(278.0)
            .frame(
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border))
                    .inner_margin(Margin::symmetric(14, 12)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Appearance").size(15.0).strong().color(p.text_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (cr, cresp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        if cresp.hovered() {
                            ui.painter().rect_filled(cr, CornerRadius::same(4), p.tab_hover_bg);
                        }
                        icons::draw_close(ui.painter(), cr.center(), p.text_muted, 4.0);
                        if cresp.clicked() {
                            actions.push(UiAction::ToggleSettings);
                        }
                    });
                });
                ui.add_space(8.0);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(RichText::new("THEME").size(10.5).strong().color(p.text_muted));
                    ui.add_space(6.0);

                    egui::Grid::new("theme_swatches")
                        .num_columns(2)
                        .spacing(Vec2::new(8.0, 8.0))
                        .show(ui, |ui| {
                            for (i, preset) in ThemeConfig::builtin_themes().iter().enumerate() {
                                let selected = preset.name.eq_ignore_ascii_case(&input.theme.name);
                                let bg = {
                                    let c = preset.background_rgb();
                                    Color32::from_rgb(c[0], c[1], c[2])
                                };
                                let fg = {
                                    let c = preset.foreground_rgb();
                                    Color32::from_rgb(c[0], c[1], c[2])
                                };
                                let [r, g, b] = preset.ansi_rgb(4);
                                let accent_sw = Color32::from_rgb(r, g, b);
                                let [gr, gg, gb] = preset.ansi_rgb(2);
                                let green_sw = Color32::from_rgb(gr, gg, gb);

                                let (sw_rect, sw_resp) =
                                    ui.allocate_exact_size(Vec2::new(118.0, 56.0), Sense::click());
                                ui.painter().rect_filled(sw_rect, CornerRadius::same(8), bg);
                                ui.painter().rect_stroke(
                                    sw_rect,
                                    CornerRadius::same(8),
                                    Stroke::new(
                                        if selected { 2.0 } else { 1.0 },
                                        if selected { p.accent } else { p.border },
                                    ),
                                    egui::StrokeKind::Middle,
                                );
                                ui.painter().text(
                                    egui::pos2(sw_rect.min.x + 10.0, sw_rect.min.y + 18.0),
                                    egui::Align2::LEFT_CENTER,
                                    "PS >_",
                                    egui::FontId::monospace(11.5),
                                    accent_sw,
                                );
                                ui.painter().text(
                                    egui::pos2(sw_rect.min.x + 56.0, sw_rect.min.y + 18.0),
                                    egui::Align2::LEFT_CENTER,
                                    "ok",
                                    egui::FontId::monospace(11.5),
                                    green_sw,
                                );
                                ui.painter().text(
                                    egui::pos2(sw_rect.min.x + 10.0, sw_rect.max.y - 14.0),
                                    egui::Align2::LEFT_CENTER,
                                    &preset.name,
                                    egui::FontId::proportional(11.0),
                                    fg,
                                );
                                if sw_resp.clicked() {
                                    actions.push(UiAction::ApplyTheme(preset.name.clone()));
                                }
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });

                    ui.add_space(14.0);
                    ui.label(RichText::new("TYPOGRAPHY").size(10.5).strong().color(p.text_muted));
                    ui.add_space(6.0);

                    let mut selected_font = input.font_family.to_string();
                    egui::ComboBox::from_id_salt("settings_font_family")
                        .selected_text(&selected_font)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for name in input.available_mono_fonts {
                                if ui.selectable_value(&mut selected_font, name.clone(), name).changed()
                                {
                                    actions.push(UiAction::UpdateFontFamily(name.clone()));
                                }
                            }
                        });

                    ui.add_space(8.0);
                    let mut size = input.font_size;
                    if ui
                        .add(egui::Slider::new(&mut size, 10.0..=28.0).text("Font Size"))
                        .changed()
                    {
                        actions.push(UiAction::UpdateFontSize(size));
                    }

                    let mut lh = input.line_height;
                    if ui
                        .add(egui::Slider::new(&mut lh, 1.0..=1.6).step_by(0.02).text("Line Height"))
                        .changed()
                    {
                        actions.push(UiAction::UpdateLineHeight(lh));
                    }

                    let mut px = input.padding_x;
                    if ui
                        .add(egui::Slider::new(&mut px, 0.0..=32.0).text("Padding X"))
                        .changed()
                    {
                        actions.push(UiAction::UpdatePadding {
                            x: px,
                            y: input.padding_y,
                        });
                    }
                    let mut py = input.padding_y;
                    if ui
                        .add(egui::Slider::new(&mut py, 0.0..=28.0).text("Padding Y"))
                        .changed()
                    {
                        actions.push(UiAction::UpdatePadding {
                            x: input.padding_x,
                            y: py,
                        });
                    }

                    ui.add_space(14.0);
                    ui.label(RichText::new("CURSOR").size(10.5).strong().color(p.text_muted));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        for (style, label) in [
                            (CursorStyleConfig::Beam, "Bar"),
                            (CursorStyleConfig::Block, "Block"),
                            (CursorStyleConfig::Underline, "Underline"),
                        ] {
                            let active = input.cursor_style == style;
                            if ui.selectable_label(active, label).clicked() {
                                actions.push(UiAction::SetCursorStyle(style));
                            }
                        }
                    });
                    let mut blink = input.cursor_blink;
                    if ui.checkbox(&mut blink, "Blink cursor").changed() {
                        actions.push(UiAction::ToggleCursorBlink);
                    }

                    ui.add_space(12.0);
                    ui.label(RichText::new("SELECTION").size(10.5).strong().color(p.text_muted));
                    ui.add_space(6.0);
                    let mut copy_on_select = input.copy_on_select;
                    if ui.checkbox(&mut copy_on_select, "Copy on select").changed() {
                        actions.push(UiAction::ToggleCopyOnSelect);
                    }

                    ui.add_space(12.0);
                    ui.label(RichText::new("WINDOW").size(10.5).strong().color(p.text_muted));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Backdrop").color(p.text_muted));
                        if ui.button(input.backdrop.label()).clicked() {
                            actions.push(UiAction::CycleBackdrop);
                        }
                    });

                    ui.add_space(16.0);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Save to config.toml").color(Color32::WHITE),
                            )
                            .fill(p.accent)
                            .min_size(Vec2::new(ui.available_width(), 32.0)),
                        )
                        .clicked()
                    {
                        actions.push(UiAction::SaveConfig);
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(truncate_path(input.config_path, 38))
                            .size(10.0)
                            .color(p.text_muted),
                    );
                });
            });
    }

    // ─── Central Transparent Terminal Viewport ───────────────────────────────
    // Leave root_ui's remaining rect unconsumed so egui_wants_pointer_input() stays false over the terminal.
    let central = ui.available_rect_before_wrap();

    // ─── Floating Find Bar (`Ctrl+Shift+F`) ─────────────────────────────────
    if state.show_find {
        egui::Area::new(Id::unique("find_overlay"))
            .order(egui::Order::Foreground)
            .anchor(
                egui::Align2::RIGHT_TOP,
                Vec2::new(-18.0, TOP_BAR_HEIGHT + 12.0),
            )
            .show(&ctx, |ui| {
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 7))
                    .shadow(egui::Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_black_alpha(90),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let te = ui.add(
                                egui::TextEdit::singleline(&mut state.find_query)
                                    .hint_text("Find in terminal...")
                                    .desired_width(190.0),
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
                                ui.label(RichText::new(count_txt).small().color(p.text_muted));
                            }

                            let aa_btn = egui::Button::new(
                                RichText::new("Aa").small().color(if state.find_case_sensitive {
                                    Color32::WHITE
                                } else {
                                    p.text_muted
                                }),
                            )
                            .fill(if state.find_case_sensitive {
                                p.accent
                            } else {
                                Color32::TRANSPARENT
                            })
                            .corner_radius(CornerRadius::same(4));
                            if ui.add(aa_btn).on_hover_text("Match case").clicked() {
                                state.find_case_sensitive = !state.find_case_sensitive;
                                actions.push(UiAction::SearchQueryChanged {
                                    query: state.find_query.clone(),
                                    case_sensitive: state.find_case_sensitive,
                                });
                            }

                            if icon_button(ui, "find_prev", "Previous (Shift+Enter)", &p, icons::draw_chevron_up) {
                                actions.push(UiAction::SearchPrev);
                            }
                            if icon_button(ui, "find_next", "Next (Enter)", &p, icons::draw_chevron_down) {
                                actions.push(UiAction::SearchNext);
                            }
                            let (cr, cresp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                            if cresp.hovered() {
                                ui.painter().rect_filled(cr, CornerRadius::same(4), p.tab_hover_bg);
                            }
                            icons::draw_close(ui.painter(), cr.center(), p.text_muted, 3.5);
                            if cresp.clicked() {
                                actions.push(UiAction::CloseFind);
                            }
                        });
                    });
            });
    }

    // ─── Command Palette (`Ctrl+Shift+P` / `F2`) ─────────────────────────────
    if state.show_palette {
        let items = filtered_palette_items(&state.palette_query);
        if state.palette_selected >= items.len() {
            state.palette_selected = 0;
        }
        if ui.input(|i| i.key_pressed(Key::ArrowDown)) && !items.is_empty() {
            state.palette_selected = (state.palette_selected + 1) % items.len();
        }
        if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !items.is_empty() {
            state.palette_selected =
                (state.palette_selected + items.len() - 1) % items.len();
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
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, TOP_BAR_HEIGHT + 28.0))
            .show(&ctx, |ui| {
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 12))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 28,
                        spread: 0,
                        color: Color32::from_black_alpha(140),
                    })
                    .show(ui, |ui| {
                        ui.set_width(500.0);
                        let te = ui.add(
                            egui::TextEdit::singleline(&mut state.palette_query)
                                .hint_text("Type a command...")
                                .desired_width(496.0)
                                .margin(Margin::symmetric(10, 7)),
                        );
                        if state.palette_focus_pending {
                            te.request_focus();
                            state.palette_focus_pending = false;
                        }
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical()
                            .max_height(340.0)
                            .show(ui, |ui| {
                                if items.is_empty() {
                                    ui.label(
                                        RichText::new("No matching commands").color(p.text_muted),
                                    );
                                }
                                for (i, item) in items.iter().enumerate() {
                                    let is_sel = i == state.palette_selected;
                                    let row_resp = Frame::NONE
                                        .fill(if is_sel {
                                            p.accent.linear_multiply(0.28)
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(10, 7))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.add_sized(
                                                    Vec2::new(58.0, 18.0),
                                                    egui::Label::new(
                                                        RichText::new(item.category)
                                                            .small()
                                                            .color(p.text_muted),
                                                    )
                                                    .halign(Align::Min),
                                                );
                                                ui.label(
                                                    RichText::new(item.label)
                                                        .color(p.text_primary),
                                                );
                                                if !item.shortcut.is_empty() {
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            Frame::NONE
                                                                .fill(p.keycap_bg)
                                                                .corner_radius(CornerRadius::same(4))
                                                                .inner_margin(Margin::symmetric(6, 2))
                                                                .show(ui, |ui| {
                                                                    ui.label(
                                                                        RichText::new(item.shortcut)
                                                                            .size(10.5)
                                                                            .color(p.text_muted),
                                                                    );
                                                                });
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
    }

    // ─── Right-Click Context Menu ────────────────────────────────────────────
    if let Some(pos) = state.context_menu_pos {
        egui::Area::new(Id::unique("term_context_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(&ctx, |ui| {
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(6, 6))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(110),
                    })
                    .show(ui, |ui| {
                        ui.set_min_width(176.0);
                        let mut close = false;
                        if ui
                            .add_enabled(
                                input.has_selection,
                                egui::Button::new("Copy   Ctrl+Shift+C"),
                            )
                            .clicked()
                        {
                            actions.push(UiAction::CopySelection);
                            close = true;
                        }
                        if ui.button("Paste   Ctrl+V").clicked() {
                            actions.push(UiAction::PasteClipboard);
                            close = true;
                        }
                        ui.separator();
                        if ui.button("Split Right   Alt+Shift+D").clicked() {
                            actions.push(UiAction::SplitFocused(SplitDirection::Horizontal));
                            close = true;
                        }
                        if ui.button("Split Down   Alt+Shift+-").clicked() {
                            actions.push(UiAction::SplitFocused(SplitDirection::Vertical));
                            close = true;
                        }
                        ui.separator();
                        if ui.button("Find...   Ctrl+Shift+F").clicked() {
                            actions.push(UiAction::OpenFind);
                            close = true;
                        }
                        if ui.button("Clear Terminal").clicked() {
                            actions.push(UiAction::ClearTerminal);
                            close = true;
                        }
                        if ui.button("Settings...   Ctrl+,").clicked() {
                            actions.push(UiAction::ToggleSettings);
                            close = true;
                        }
                        if close || ui.input(|i| i.key_pressed(Key::Escape)) {
                            state.context_menu_pos = None;
                        }
                    });
            });
    }

    // ─── New Workspace Fluent Modal (`Ctrl+Shift+N`) ─────────────────────────
    if state.show_new_workspace {
        let sanitized = sanitize_dir_path(&state.new_ws_dir);
        let dir_empty = sanitized.as_os_str().is_empty();
        let dir_exists = !dir_empty && sanitized.exists();
        let dir_is_dir = dir_exists && sanitized.is_dir();

        if ui.input(|i| i.key_pressed(Key::Escape)) {
            state.show_new_workspace = false;
            state.new_ws_error = None;
        }

        egui::Area::new(Id::unique("new_workspace_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                Frame::NONE
                    .fill(p.overlay_bg)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(18, 16))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 28,
                        spread: 0,
                        color: Color32::from_black_alpha(140),
                    })
                    .show(ui, |ui| {
                        ui.set_width(430.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("New Workspace")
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
                                        CornerRadius::same(4),
                                        p.tab_hover_bg,
                                    );
                                }
                                icons::draw_close(ui.painter(), cr.center(), p.text_muted, 4.0);
                                if cresp.clicked() {
                                    state.show_new_workspace = false;
                                    state.new_ws_error = None;
                                }
                            });
                        });

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Project Directory")
                                .size(12.0)
                                .color(p.text_muted),
                        );
                        ui.add_space(4.0);
                        let mut submitted_by_enter = false;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let dir_te = ui.add(
                                egui::TextEdit::singleline(&mut state.new_ws_dir)
                                    .hint_text(r"D:\path\to\project")
                                    .desired_width(332.0)
                                    .margin(Margin::symmetric(9, 6)),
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
                                    egui::Button::new(RichText::new("Browse…").size(12.5))
                                        .min_size(Vec2::new(82.0, 28.0)),
                                )
                                .clicked()
                            {
                                actions.push(UiAction::BrowseWorkspaceDir);
                            }
                        });

                        ui.add_space(4.0);
                        let err_col = Color32::from_rgb(235, 108, 108);
                        if let Some(ref err) = state.new_ws_error {
                            ui.label(RichText::new(err).size(11.5).color(err_col));
                        } else if dir_empty {
                            ui.label(
                                RichText::new("Enter a folder path or click Browse…")
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                        } else if dir_is_dir {
                            ui.label(
                                RichText::new("Directory found")
                                    .size(11.5)
                                    .color(p.toast_fg),
                            );
                        } else if dir_exists {
                            ui.label(
                                RichText::new("Path is a file, not a directory")
                                    .size(11.5)
                                    .color(err_col),
                            );
                        } else {
                            ui.label(
                                RichText::new("Directory does not exist")
                                    .size(11.5)
                                    .color(err_col),
                            );
                        }

                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Workspace Name")
                                .size(12.0)
                                .color(p.text_muted),
                        );
                        ui.add_space(4.0);
                        let name_te = ui.add(
                            egui::TextEdit::singleline(&mut state.new_ws_name)
                                .hint_text("Auto-filled from folder name")
                                .desired_width(422.0)
                                .margin(Margin::symmetric(9, 6)),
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
                            });
                        }

                        ui.add_space(14.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if !dir_empty && dir_is_dir {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Create").color(Color32::WHITE),
                                        )
                                        .fill(p.accent)
                                        .min_size(Vec2::new(84.0, 30.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(UiAction::CreateWorkspace {
                                        name: state.new_ws_name.trim().to_string(),
                                        root_dir: sanitized.clone(),
                                        create_dir_if_missing: false,
                                    });
                                }
                            } else if !dir_empty && !dir_exists {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Create Folder & Add")
                                                .color(Color32::WHITE),
                                        )
                                        .fill(p.accent)
                                        .min_size(Vec2::new(146.0, 30.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(UiAction::CreateWorkspace {
                                        name: state.new_ws_name.trim().to_string(),
                                        root_dir: sanitized.clone(),
                                        create_dir_if_missing: true,
                                    });
                                }
                            } else {
                                ui.add_enabled(
                                    false,
                                    egui::Button::new("Create").min_size(Vec2::new(84.0, 30.0)),
                                );
                            }

                            if ui
                                .add(
                                    egui::Button::new("Cancel").min_size(Vec2::new(76.0, 30.0)),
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

    // ─── Transient Zoom HUD Pill ─────────────────────────────────────────────
    if let Some((size, base, at)) = state.zoom_hud {
        if at.elapsed().as_millis() < 1200 {
            let pct = (size / base.max(1.0) * 100.0).round();
            egui::Area::new(Id::unique("zoom_hud"))
                .order(egui::Order::Tooltip)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .interactable(false)
                .show(&ctx, |ui| {
                    Frame::NONE
                        .fill(p.overlay_bg)
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(16, 8))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{size:.0}px · {pct:.0}%"))
                                    .size(14.0)
                                    .strong()
                                    .color(p.text_primary),
                            );
                        });
                });
        } else {
            state.zoom_hud = None;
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
        egui_wants_keyboard: ctx.egui_wants_keyboard_input() || state.any_modal_open(),
        egui_wants_pointer: ctx.egui_wants_pointer_input()
            || state.any_modal_open()
            || state.context_menu_pos.is_some(),
    }
}

fn icon_button(
    ui: &mut Ui,
    _id_salt: &str,
    tooltip: &str,
    p: &FluentPalette,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), p.tab_hover_bg);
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
        PaletteItem { category: "Tab", label: "New Tab", shortcut: "Ctrl+Shift+T", cmd: PaletteCmd::NewTab },
        PaletteItem { category: "Pane", label: "Split Right", shortcut: "Alt+Shift+D", cmd: PaletteCmd::SplitRight },
        PaletteItem { category: "Pane", label: "Split Down", shortcut: "Alt+Shift+-", cmd: PaletteCmd::SplitDown },
        PaletteItem { category: "Pane", label: "Close Pane", shortcut: "Ctrl+Shift+W", cmd: PaletteCmd::ClosePane },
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
        PaletteItem { category: "Theme", label: "Windows Charcoal", shortcut: "", cmd: PaletteCmd::ApplyThemeCharcoal },
        PaletteItem { category: "Theme", label: "Campbell (Windows Terminal)", shortcut: "", cmd: PaletteCmd::ApplyThemeCampbell },
        PaletteItem { category: "Theme", label: "One Half Dark", shortcut: "", cmd: PaletteCmd::ApplyThemeOneHalf },
        PaletteItem { category: "Theme", label: "Windows Light", shortcut: "", cmd: PaletteCmd::ApplyThemeLight },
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

    fn run_chrome_frame(
        ctx: &Context,
        state: &mut UiState,
        workspaces: &[Workspace],
        theme: &ThemeConfig,
        pointer: Option<Pos2>,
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
                    show_sidebar: true,
                    sidebar_width: 228.0,
                    backdrop: BackdropMode::MicaAlt,
                    maximized: false,
                    active_shell_name: "PowerShell",
                    active_shell_kind: ShellKind::Pwsh,
                    tab_shell_kinds: &[ShellKind::Pwsh],
                    active_cwd: r"D:\zh_project\aeterm",
                    active_dims: (120, 32),
                    active_display_offset: 0,
                    config_path: r"C:\Users\demo\config.toml",
                    theme,
                    font_family: "Cascadia Mono",
                    font_size: 15.0,
                    base_font_size: 15.0,
                    line_height: 1.18,
                    padding_x: 16.0,
                    padding_y: 12.0,
                    cursor_style: CursorStyleConfig::Beam,
                    cursor_blink: true,
                    has_selection: false,
                    copy_on_select: false,
                },
            ));
        });
        full.drop_without_applying_deltas();
        out.expect("ui output")
    }

    #[test]
    fn pointer_over_terminal_viewport_passes_through_egui() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());
        let mut state = UiState::default();
        let theme = ThemeConfig::windows_charcoal();
        let workspaces = vec![Workspace::new(
            "aeterm",
            PathBuf::from(r"D:\zh_project\aeterm"),
            Tab::new("pwsh", PaneId::new()),
        )];

        // Frame 1 establishes panel layout and root_ui_available_rect.
        let layout = run_chrome_frame(&ctx, &mut state, &workspaces, &theme, None);
        let vp = layout.terminal_viewport_logical;
        assert!(vp.width > 500.0 && vp.height > 400.0);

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
            Some(Pos2::new(300.0, 10.0)),
        );
        assert!(ctx.is_pointer_over_egui(), "topbar should hit egui");

        // Sidebar
        run_chrome_frame(
            &ctx,
            &mut state,
            &workspaces,
            &theme,
            Some(Pos2::new(50.0, 200.0)),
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
}

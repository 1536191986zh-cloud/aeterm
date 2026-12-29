use aeterm_core::{BackdropMode, Rect, ShellProfile, SplitDirection, Workspace};
use egui::{
    Align, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Id,
    Layout, Margin, RichText, Sense, Stroke, UiBuilder, Vec2,
};
use std::path::PathBuf;
use std::sync::Arc;

pub const TOP_BAR_HEIGHT: f32 = 36.0;
pub const STATUS_BAR_HEIGHT: f32 = 22.0;

#[derive(Debug, Clone)]
pub enum UiAction {
    ToggleSidebar,
    SelectWorkspace(usize),
    CreateWorkspace { name: String, root_dir: PathBuf },
    DeleteWorkspace(usize),
    SelectTab(usize),
    CloseTab(usize),
    NewTab(Option<String>),
    SplitFocused(SplitDirection),
    CycleBackdrop,
    WindowDrag,
    WindowToggleMaximize,
    WindowMinimize,
    WindowClose,
}

#[derive(Default)]
pub struct UiState {
    pub show_new_workspace: bool,
    pub new_ws_name: String,
    pub new_ws_dir: String,
    pub status_toast: Option<(String, std::time::Instant)>,
}

impl UiState {
    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), std::time::Instant::now()));
    }
}

pub struct UiFrameInput<'a> {
    pub workspaces: &'a [Workspace],
    pub active_workspace: usize,
    pub shells: &'a [ShellProfile],
    pub show_sidebar: bool,
    pub sidebar_width: f32,
    pub backdrop: BackdropMode,
    pub maximized: bool,
    pub active_shell_name: &'a str,
    pub active_cwd: &'a str,
    pub active_dims: (usize, usize),
    pub config_path: &'a str,
}

pub struct UiFrameOutput {
    pub actions: Vec<UiAction>,
    pub terminal_viewport_logical: Rect,
    pub egui_wants_keyboard: bool,
}

/// Loads Windows CJK system fonts into `egui` so Chinese workspace names/paths never render as tofu.
pub fn configure_egui_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_cjk".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .push("win_cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("win_cjk".to_owned());
            break;
        }
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
        fonts
            .font_data
            .insert("win_sym".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("win_sym".to_owned());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("win_sym".to_owned());
    }
    ctx.set_fonts(fonts);
}

pub fn apply_egui_theme(ctx: &Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgba_unmultiplied(20, 24, 33, 242);
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 28);
    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(122, 162, 247, 72);
    visuals.window_corner_radius = CornerRadius::same(8);
    ctx.set_visuals(visuals);
}

pub fn draw_chrome(
    ui: &mut egui::Ui,
    state: &mut UiState,
    input: UiFrameInput<'_>,
) -> UiFrameOutput {
    let ctx = ui.ctx().clone();
    let mut actions = Vec::new();
    let bar_bg = Color32::from_rgba_unmultiplied(16, 19, 27, 210);
    let sidebar_bg = Color32::from_rgba_unmultiplied(14, 17, 24, 215);
    let border_col = Color32::from_rgba_unmultiplied(255, 255, 255, 22);
    let accent = Color32::from_rgb(122, 162, 247);
    let muted = Color32::from_rgb(142, 152, 176);

    // Top integrated titlebar + tab strip
    egui::Panel::top("aeterm_topbar")
        .exact_size(TOP_BAR_HEIGHT)
        .frame(
            Frame::NONE
                .fill(bar_bg)
                .stroke(Stroke::new(1.0, border_col))
                .inner_margin(Margin::symmetric(8, 0)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if ui
                    .button("≡")
                    .on_hover_text("Toggle workspace sidebar (Ctrl+B)")
                    .clicked()
                {
                    actions.push(UiAction::ToggleSidebar);
                }

                if let Some(ws) = input.workspaces.get(input.active_workspace) {
                    ui.label(
                        RichText::new(&ws.name)
                            .strong()
                            .color(Color32::from_rgb(228, 234, 246)),
                    );
                    ui.separator();

                    for (idx, tab) in ws.tabs.iter().enumerate() {
                        let is_active = idx == ws.active_tab;
                        let bg = if is_active {
                            Color32::from_rgba_unmultiplied(122, 162, 247, 46)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 10)
                        };
                        let stroke = if is_active {
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(122, 162, 247, 130))
                        } else {
                            Stroke::NONE
                        };
                        Frame::NONE
                            .fill(bg)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let label = RichText::new(truncate_label(&tab.title, 20)).color(
                                        if is_active {
                                            Color32::WHITE
                                        } else {
                                            muted
                                        },
                                    );
                                    if ui.add(egui::Button::new(label).frame(false)).clicked() {
                                        actions.push(UiAction::SelectTab(idx));
                                    }
                                    if ws.tabs.len() > 1
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("×").size(12.0).color(muted),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                    {
                                        actions.push(UiAction::CloseTab(idx));
                                    }
                                });
                            });
                    }
                }

                if ui
                    .button("+")
                    .on_hover_text("New tab (Ctrl+Shift+T)")
                    .clicked()
                {
                    actions.push(UiAction::NewTab(None));
                }

                ui.menu_button("▾", |ui| {
                    ui.label(RichText::new("Open Shell").small().color(muted));
                    ui.separator();
                    for shell in input.shells {
                        if ui.button(&shell.name).clicked() {
                            actions.push(UiAction::NewTab(Some(shell.id.clone())));
                            ui.close();
                        }
                    }
                });

                // Draggable empty space inside the custom titlebar
                let drag_width = (ui.available_width() - 185.0).max(16.0);
                let drag_rect = ui.allocate_space(Vec2::new(drag_width, TOP_BAR_HEIGHT - 4.0)).1;
                let drag_resp =
                    ui.interact(drag_rect, Id::unique("titlebar_drag"), Sense::click_and_drag());
                if drag_resp.double_clicked() {
                    actions.push(UiAction::WindowToggleMaximize);
                } else if drag_resp.drag_started() {
                    actions.push(UiAction::WindowDrag);
                }

                // Right-aligned backdrop toggle & window controls
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new("×").min_size(Vec2::new(28.0, 24.0)))
                        .on_hover_text("Close")
                        .clicked()
                    {
                        actions.push(UiAction::WindowClose);
                    }
                    let max_glyph = if input.maximized { "❐" } else { "□" };
                    if ui
                        .add(egui::Button::new(max_glyph).min_size(Vec2::new(28.0, 24.0)))
                        .on_hover_text("Maximize / Restore")
                        .clicked()
                    {
                        actions.push(UiAction::WindowToggleMaximize);
                    }
                    if ui
                        .add(egui::Button::new("—").min_size(Vec2::new(28.0, 24.0)))
                        .on_hover_text("Minimize")
                        .clicked()
                    {
                        actions.push(UiAction::WindowMinimize);
                    }
                    if ui
                        .button(RichText::new(input.backdrop.label()).small().color(accent))
                        .on_hover_text("Cycle Win11 backdrop material")
                        .clicked()
                    {
                        actions.push(UiAction::CycleBackdrop);
                    }
                });
            });
        });

    // Bottom status bar
    egui::Panel::bottom("aeterm_statusbar")
        .exact_size(STATUS_BAR_HEIGHT)
        .frame(
            Frame::NONE
                .fill(bar_bg)
                .stroke(Stroke::new(1.0, border_col))
                .inner_margin(Margin::symmetric(10, 0)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(input.active_shell_name).small().color(accent));
                ui.separator();
                ui.label(
                    RichText::new(truncate_path(input.active_cwd, 64))
                        .small()
                        .color(muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{}×{}", input.active_dims.0, input.active_dims.1))
                            .small()
                            .color(muted),
                    );
                    if let Some((msg, at)) = &state.status_toast {
                        if at.elapsed().as_secs() < 4 {
                            ui.separator();
                            ui.label(
                                RichText::new(msg)
                                    .small()
                                    .color(Color32::from_rgb(158, 206, 106)),
                            );
                        }
                    }
                });
            });
        });

    // Optional collapsible left workspace sidebar
    if input.show_sidebar {
        egui::Panel::left("aeterm_sidebar")
            .exact_size(input.sidebar_width)
            .frame(
                Frame::NONE
                    .fill(sidebar_bg)
                    .stroke(Stroke::new(1.0, border_col))
                    .inner_margin(Margin::symmetric(10, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("WORKSPACES").small().strong().color(muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .small_button("+")
                            .on_hover_text("Create workspace")
                            .clicked()
                        {
                            state.show_new_workspace = true;
                            if state.new_ws_dir.is_empty() {
                                state.new_ws_dir = input.active_cwd.to_string();
                            }
                        }
                    });
                });
                ui.add_space(6.0);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (idx, ws) in input.workspaces.iter().enumerate() {
                        let is_active = idx == input.active_workspace;
                        let card_bg = if is_active {
                            Color32::from_rgba_unmultiplied(122, 162, 247, 36)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 8)
                        };
                        let card_stroke = if is_active {
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(122, 162, 247, 110))
                        } else {
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14))
                        };

                        let resp = Frame::NONE
                            .fill(card_bg)
                            .stroke(card_stroke)
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(9, 7))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    // Status dot placeholder for V0.2 agent state integration.
                                    let dot_col = if is_active { accent } else { muted };
                                    ui.label(RichText::new("●").size(10.0).color(dot_col));
                                    ui.label(
                                        RichText::new(&ws.name)
                                            .strong()
                                            .color(Color32::from_rgb(230, 234, 244)),
                                    );
                                    if input.workspaces.len() > 1 {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("×")
                                                                .small()
                                                                .color(muted),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .on_hover_text("Remove workspace")
                                                    .clicked()
                                                {
                                                    actions.push(UiAction::DeleteWorkspace(idx));
                                                }
                                            },
                                        );
                                    }
                                });
                                ui.label(
                                    RichText::new(truncate_path(
                                        &ws.root_dir.to_string_lossy(),
                                        26,
                                    ))
                                    .small()
                                    .color(muted),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} tabs · {} panes",
                                        ws.tabs.len(),
                                        ws.total_panes()
                                    ))
                                    .small()
                                    .color(Color32::from_rgb(110, 120, 145)),
                                );
                            })
                            .response;

                        if ui
                            .interact(resp.rect, ui.scope_id().with(("ws_card", idx)), Sense::click())
                            .clicked()
                        {
                            actions.push(UiAction::SelectWorkspace(idx));
                        }
                        ui.add_space(6.0);
                    }
                });

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(
                        RichText::new(truncate_path(input.config_path, 30))
                            .small()
                            .color(Color32::from_rgb(95, 105, 130)),
                    )
                    .on_hover_text("Config file (hot-reload enabled)");
                    ui.add_space(4.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .button("Split Right")
                            .on_hover_text("Alt+Shift+D")
                            .clicked()
                        {
                            actions.push(UiAction::SplitFocused(SplitDirection::Horizontal));
                        }
                        if ui
                            .button("Split Down")
                            .on_hover_text("Alt+Shift+-")
                            .clicked()
                        {
                            actions.push(UiAction::SplitFocused(SplitDirection::Vertical));
                        }
                    });
                    ui.label(RichText::new("PANES").small().strong().color(muted));
                });
            });
    }

    // New workspace modal
    if state.show_new_workspace {
        egui::Window::new("New Workspace")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(&ctx, |ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut state.new_ws_name);
                ui.add_space(6.0);
                ui.label("Project Directory");
                ui.text_edit_singleline(&mut state.new_ws_dir);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Create").clicked() {
                        let name = state.new_ws_name.trim().to_string();
                        let dir = PathBuf::from(state.new_ws_dir.trim());
                        if !name.is_empty() {
                            actions.push(UiAction::CreateWorkspace {
                                name,
                                root_dir: dir,
                            });
                            state.new_ws_name.clear();
                            state.show_new_workspace = false;
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        state.show_new_workspace = false;
                    }
                });
            });
    }

    // Leave central area transparent so our custom wgpu terminal renderer shines through.
    let central = egui::CentralPanel::default()
        .frame(Frame::NONE)
        .show(ui, |ui| {
            let _ = ui.new_child(UiBuilder::new().max_rect(ui.max_rect()));
            ui.max_rect()
        })
        .inner;

    UiFrameOutput {
        actions,
        terminal_viewport_logical: Rect::new(
            central.min.x,
            central.min.y,
            central.width(),
            central.height(),
        ),
        egui_wants_keyboard: ctx.egui_wants_keyboard_input(),
    }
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

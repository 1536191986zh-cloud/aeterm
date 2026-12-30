use aeterm_core::{CursorSnapshot, PaneId, Rect};
use aeterm_render::{preedit_display_cols, CellMetrics};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::Window;

/// Tracks which UI surface currently owns the window's Windows IME session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImeOwner {
    #[default]
    Terminal,
    EguiText,
    EguiModal,
}

/// Actions the frame loop should perform when coordinating IME ownership with `egui-winit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OwnerTransition {
    pub interrupt_os_composition: bool,
    pub suppress_egui_ime_disable: bool,
}

/// Tracks active Chinese IME composition state, ownership, and debounced candidate area.
#[derive(Debug, Default)]
pub struct TerminalImeState {
    pub preedit: String,
    pub cursor_range: Option<(usize, usize)>,
    ime_allowed: bool,
    owner: ImeOwner,
    last_active_pane: Option<PaneId>,
    last_cursor_area: Option<(i32, i32, u32, u32)>,
}

impl TerminalImeState {
    pub fn is_composing(&self) -> bool {
        !self.preedit.is_empty()
    }

    pub fn set_preedit(&mut self, text: String, cursor: Option<(usize, usize)>) {
        self.preedit = text;
        self.cursor_range = cursor;
    }

    pub fn clear(&mut self) {
        self.preedit.clear();
        self.cursor_range = None;
    }

    pub fn active_preedit(&self) -> Option<(&str, Option<(usize, usize)>)> {
        (!self.preedit.is_empty()).then_some((self.preedit.as_str(), self.cursor_range))
    }

    pub fn mark_ime_allowed(&mut self, allowed: bool) {
        self.ime_allowed = allowed;
    }

    pub fn invalidate_cursor_area(&mut self) {
        self.last_cursor_area = None;
    }

    pub fn ensure_ime_allowed(&mut self, window: &Window) {
        if !self.ime_allowed {
            window.set_ime_allowed(true);
            self.ime_allowed = true;
            self.last_cursor_area = None;
        }
    }

    pub fn cancel_composition(&mut self, window: &Window) {
        if self.is_composing() {
            self.clear();
            // Toggle IME off/on to interrupt any active OS composition session without losing state.
            window.set_ime_allowed(false);
            window.set_ime_allowed(true);
            self.ime_allowed = true;
            self.last_cursor_area = None;
        } else {
            self.clear();
        }
    }

    pub fn transition_owner(
        &mut self,
        new_owner: ImeOwner,
        active_pane: Option<PaneId>,
    ) -> OwnerTransition {
        let pane_changed = self.last_active_pane != active_pane;
        let owner_changed = self.owner != new_owner;
        let interrupt_os_composition = self.is_composing()
            && ((self.owner == ImeOwner::Terminal && new_owner != ImeOwner::Terminal)
                || (new_owner == ImeOwner::Terminal && pane_changed));
        let suppress_egui_ime_disable = new_owner != ImeOwner::EguiText;

        if owner_changed || pane_changed {
            self.last_cursor_area = None;
        }
        if interrupt_os_composition || new_owner != ImeOwner::Terminal {
            self.clear();
        }

        self.owner = new_owner;
        self.last_active_pane = active_pane;

        OwnerTransition {
            interrupt_os_composition,
            suppress_egui_ime_disable,
        }
    }

    pub fn compute_cursor_area(
        pane_rect: Rect,
        padding_x: f32,
        padding_y: f32,
        cursor: CursorSnapshot,
        rows: usize,
        preedit_cols: usize,
        metrics: CellMetrics,
    ) -> (i32, i32, u32, u32) {
        let line = cursor.line.min(rows.saturating_sub(1));
        let x = (pane_rect.x + padding_x + cursor.col as f32 * metrics.width).max(0.0);
        let y = (pane_rect.y + padding_y + line as f32 * metrics.height).max(0.0);
        let span_cols = preedit_cols.max(1) as f32;
        let max_w = (pane_rect.x + pane_rect.width - x).max(metrics.width);
        let w = (span_cols * metrics.width).min(max_w).ceil().max(1.0) as u32;
        let h = metrics.height.ceil().max(1.0) as u32;
        (x.round() as i32, y.round() as i32, w, h)
    }

    /// Anchors the OS IME candidate popup directly beneath the focused terminal cursor cell,
    /// debouncing redundant Win32 calls when the area has not changed.
    #[allow(clippy::too_many_arguments)]
    pub fn sync_cursor_area(
        &mut self,
        window: &Window,
        pane_rect: Rect,
        padding_x: f32,
        padding_y: f32,
        cursor: CursorSnapshot,
        rows: usize,
        metrics: CellMetrics,
    ) {
        let preedit_cols = preedit_display_cols(&self.preedit);
        let area = Self::compute_cursor_area(
            pane_rect,
            padding_x,
            padding_y,
            cursor,
            rows,
            preedit_cols,
            metrics,
        );
        if self.last_cursor_area != Some(area) {
            self.last_cursor_area = Some(area);
            window.set_ime_cursor_area(
                PhysicalPosition::new(area.0, area.1),
                PhysicalSize::new(area.2, area.3),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aeterm_core::CursorShapeSnapshot;

    #[test]
    fn transitions_owner_between_terminal_and_egui_surfaces() {
        let p1 = PaneId::new();
        let p2 = PaneId::new();
        let mut ime = TerminalImeState::default();

        // Initial sync to Terminal does not interrupt and suppresses egui IME disable.
        let t = ime.transition_owner(ImeOwner::Terminal, Some(p1));
        assert!(!t.interrupt_os_composition);
        assert!(t.suppress_egui_ime_disable);

        // Switching to EguiText while composing interrupts OS composition and clears preedit.
        ime.set_preedit("zhong".into(), Some((5, 5)));
        let t = ime.transition_owner(ImeOwner::EguiText, Some(p1));
        assert!(t.interrupt_os_composition);
        assert!(!t.suppress_egui_ime_disable);
        assert!(!ime.is_composing());

        // Returning to Terminal suppresses egui IME disable so IME stays enabled.
        let t = ime.transition_owner(ImeOwner::Terminal, Some(p1));
        assert!(!t.interrupt_os_composition);
        assert!(t.suppress_egui_ime_disable);

        // Switching to EguiModal while composing interrupts and clears preedit.
        ime.set_preedit("ni".into(), None);
        let t = ime.transition_owner(ImeOwner::EguiModal, Some(p1));
        assert!(t.interrupt_os_composition);
        assert!(t.suppress_egui_ime_disable);
        assert!(!ime.is_composing());

        // Returning to Terminal on a different pane with no preedit does not interrupt.
        let t = ime.transition_owner(ImeOwner::Terminal, Some(p2));
        assert!(!t.interrupt_os_composition);
        assert!(t.suppress_egui_ime_disable);

        // Changing active pane while composing interrupts and clears preedit.
        ime.set_preedit("hao".into(), Some((3, 3)));
        let t = ime.transition_owner(ImeOwner::Terminal, Some(p1));
        assert!(t.interrupt_os_composition);
        assert!(t.suppress_egui_ime_disable);
        assert!(!ime.is_composing());
    }

    #[test]
    fn computes_cursor_area_with_preedit_and_clamping() {
        let pane_rect = Rect::new(200.0, 40.0, 300.0, 200.0);
        let metrics = CellMetrics {
            width: 10.0,
            height: 20.0,
            ascent: 16.0,
            font_size_px: 15.0,
        };
        let cursor = CursorSnapshot {
            col: 5,
            line: 3,
            shape: CursorShapeSnapshot::Block,
            visible: true,
        };

        // Without preedit: single cell width.
        let idle = TerminalImeState::compute_cursor_area(pane_rect, 8.0, 6.0, cursor, 10, 0, metrics);
        assert_eq!(idle, (258, 106, 10, 20));

        // With preedit spanning 6 cols: expands width accordingly.
        let active =
            TerminalImeState::compute_cursor_area(pane_rect, 8.0, 6.0, cursor, 10, 6, metrics);
        assert_eq!(active, (258, 106, 60, 20));

        // Near right edge & out-of-range line: clamps both width and line.
        let edge_cursor = CursorSnapshot {
            col: 27,
            line: 25,
            shape: CursorShapeSnapshot::Block,
            visible: true,
        };
        let clamped = TerminalImeState::compute_cursor_area(
            pane_rect,
            8.0,
            6.0,
            edge_cursor,
            10,
            10,
            metrics,
        );
        assert_eq!(clamped, (478, 226, 22, 20));
    }
}

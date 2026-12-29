use aeterm_core::{CursorSnapshot, Rect};
use aeterm_render::CellMetrics;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::Window;

/// Tracks active Chinese IME composition state for the focused terminal pane.
#[derive(Debug, Default)]
pub struct TerminalImeState {
    pub preedit: String,
    pub cursor_range: Option<(usize, usize)>,
}

impl TerminalImeState {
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

    /// Anchors the OS IME candidate popup directly beneath the focused terminal cursor cell.
    pub fn sync_cursor_area(
        window: &Window,
        pane_rect: Rect,
        padding_x: f32,
        padding_y: f32,
        cursor: CursorSnapshot,
        metrics: CellMetrics,
    ) {
        let x = (pane_rect.x + padding_x + cursor.col as f32 * metrics.width).max(0.0);
        let y = (pane_rect.y + padding_y + cursor.line as f32 * metrics.height).max(0.0);
        window.set_ime_cursor_area(
            PhysicalPosition::new(x as i32, y as i32),
            PhysicalSize::new(metrics.width.ceil() as u32, metrics.height.ceil() as u32),
        );
    }
}

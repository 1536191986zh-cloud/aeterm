use crate::config::{ResolvedThemePalette, ThemeConfig};
use crate::session::SessionId;
use crate::snapshot::{sanitize_dir_path, SNAPSHOT_RESTORED_MARKER};
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Processor, Rgb};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Default)]
pub struct CellFlags {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikeout: bool,
    pub dim: bool,
    pub inverse: bool,
    pub wide: bool,
    pub wide_spacer: bool,
    pub selected: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderCell {
    pub ch: char,
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub flags: CellFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShapeSnapshot {
    Block,
    Underline,
    Beam,
    HollowBlock,
}

#[derive(Debug, Clone, Copy)]
pub struct CursorSnapshot {
    pub col: usize,
    pub line: usize,
    pub shape: CursorShapeSnapshot,
    pub visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    /// Grid line index (negative = scrollback, `0..rows` = bottom screen).
    pub line: i32,
    pub start_col: usize,
    pub end_col: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    Url(String),
    Path(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoveredLink {
    /// Grid line index (negative = scrollback, `0..rows` = bottom screen).
    pub line: i32,
    pub start_col: usize,
    pub end_col: usize,
    pub target: LinkTarget,
}

#[derive(Debug, Clone)]
pub struct RenderSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<RenderCell>,
    pub cursor: CursorSnapshot,
    pub display_offset: usize,
    pub history_size: usize,
    pub title: String,
    pub cwd: PathBuf,
}

impl Default for RenderSnapshot {
    fn default() -> Self {
        Self {
            cols: 0,
            rows: 0,
            cells: Vec::new(),
            cursor: CursorSnapshot {
                col: 0,
                line: 0,
                shape: CursorShapeSnapshot::Block,
                visible: false,
            },
            display_offset: 0,
            history_size: 0,
            title: String::new(),
            cwd: PathBuf::new(),
        }
    }
}

struct TermSize {
    cols: usize,
    rows: usize,
}

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

pub type PtyWriteFn = Arc<dyn Fn(Vec<u8>) + Send + Sync + 'static>;
pub type WakeupFn = Arc<dyn Fn() + Send + Sync + 'static>;
pub type ClipboardStoreFn = Arc<dyn Fn(String) + Send + Sync + 'static>;

const MAX_QUEUED_OSC_PAYLOADS: usize = 32;

#[derive(Clone)]
struct TermSharedState {
    title: String,
    default_title: String,
    cwd: PathBuf,
    osc_payloads: Vec<String>,
}

#[derive(Clone)]
pub struct TermEventProxy {
    pty_write: PtyWriteFn,
    wakeup: WakeupFn,
    clipboard_store: ClipboardStoreFn,
    shared: Arc<Mutex<TermSharedState>>,
    generation: Arc<AtomicU64>,
}

impl EventListener for TermEventProxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::Title(title) => {
                self.shared.lock().title = title;
                self.generation.fetch_add(1, Ordering::Release);
                (self.wakeup)();
            }
            Event::ResetTitle => {
                let mut s = self.shared.lock();
                s.title = s.default_title.clone();
                self.generation.fetch_add(1, Ordering::Release);
                (self.wakeup)();
            }
            // CRITICAL: Forward DSR / terminal queries back to ConPTY so PowerShell & TUIs never hang.
            Event::PtyWrite(text) => {
                (self.pty_write)(text.into_bytes());
            }
            Event::ClipboardStore(_, text) => {
                (self.clipboard_store)(text);
            }
            Event::Wakeup => {
                (self.wakeup)();
            }
            Event::Bell => {
                (self.wakeup)();
            }
            _ => {}
        }
    }
}

pub struct TerminalSession {
    pub session_id: SessionId,
    term: Mutex<Term<TermEventProxy>>,
    processor: Mutex<Processor>,
    shared: Arc<Mutex<TermSharedState>>,
    generation: Arc<AtomicU64>,
    cols: Mutex<usize>,
    rows: Mutex<usize>,
    osc_tail: Mutex<OscCwdScanner>,
}

/// Lightweight byte-stream scanner for OSC 9;9;<cwd>, OSC 7;file://..., and agent
/// signals (OSC 9 / 99 / 777;notify / 133) so live CWD and notifications stay synchronized
/// even though `alacritty_terminal` drops unknown OSC codes.
#[derive(Default)]
struct OscCwdScanner {
    state: u8, // 0=normal, 1=saw ESC, 2=in OSC, 3=in OSC saw ESC
    buf: Vec<u8>,
}

impl OscCwdScanner {
    fn feed(&mut self, bytes: &[u8]) -> (Option<PathBuf>, Vec<String>) {
        let mut latest_cwd = None;
        let mut payloads = Vec::new();
        for &b in bytes {
            match self.state {
                0 => {
                    if b == 0x1b {
                        self.state = 1;
                    }
                }
                1 => {
                    if b == b']' {
                        self.buf.clear();
                        self.state = 2;
                    } else if b != 0x1b {
                        self.state = 0;
                    }
                }
                2 => {
                    if b == 0x07 {
                        self.dispatch_osc(&mut latest_cwd, &mut payloads);
                        self.buf.clear();
                        self.state = 0;
                    } else if b == 0x1b {
                        self.state = 3;
                    } else if self.buf.len() < 1024 {
                        self.buf.push(b);
                    } else {
                        self.buf.clear();
                        self.state = 0;
                    }
                }
                3 => {
                    if b == b'\\' {
                        self.dispatch_osc(&mut latest_cwd, &mut payloads);
                        self.buf.clear();
                        self.state = 0;
                    } else {
                        self.buf.clear();
                        self.state = 0;
                    }
                }
                _ => self.state = 0,
            }
        }
        (latest_cwd, payloads)
    }

    fn dispatch_osc(&self, latest_cwd: &mut Option<PathBuf>, payloads: &mut Vec<String>) {
        if let Some(p) = parse_cwd_osc(&self.buf) {
            *latest_cwd = Some(p);
            return;
        }
        if let Ok(s) = std::str::from_utf8(&self.buf) {
            let is_agent_signal = (s.starts_with("9;") && !s.starts_with("9;9;"))
                || s.starts_with("99;")
                || s.starts_with("777;notify;")
                || s.starts_with("133;");
            if is_agent_signal {
                payloads.push(s.to_string());
            }
        }
    }
}

fn parse_cwd_osc(raw: &[u8]) -> Option<PathBuf> {
    let s = std::str::from_utf8(raw).ok()?;
    if let Some(rest) = s.strip_prefix("9;9;") {
        let cleaned = sanitize_dir_path(rest);
        if !cleaned.as_os_str().is_empty() {
            return Some(cleaned);
        }
    }
    if let Some(rest) = s.strip_prefix("7;file://") {
        let path_part = rest.find('/').map(|idx| &rest[idx..])?;
        let decoded = percent_decode(path_part);
        // Windows file URI looks like `/C:/Users/...`
        let win_path = decoded.strip_prefix('/').unwrap_or(&decoded);
        if win_path.len() >= 2 && win_path.as_bytes()[1] == b':' {
            return Some(PathBuf::from(win_path.replace('/', "\\")));
        }
        return Some(PathBuf::from(decoded));
    }
    None
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl TerminalSession {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        session_id: SessionId,
        cols: usize,
        rows: usize,
        scrollback: usize,
        default_title: String,
        cwd: PathBuf,
        pty_write: PtyWriteFn,
        wakeup: WakeupFn,
        clipboard_store: ClipboardStoreFn,
    ) -> Self {
        let cols = cols.max(2);
        let rows = rows.max(2);
        let shared = Arc::new(Mutex::new(TermSharedState {
            title: default_title.clone(),
            default_title,
            cwd,
            osc_payloads: Vec::new(),
        }));
        let generation = Arc::new(AtomicU64::new(1));
        let proxy = TermEventProxy {
            pty_write,
            wakeup,
            clipboard_store,
            shared: Arc::clone(&shared),
            generation: Arc::clone(&generation),
        };
        let config = TermConfig {
            scrolling_history: scrollback,
            ..TermConfig::default()
        };
        let term = Term::new(config, &TermSize { cols, rows }, proxy);

        Self {
            session_id,
            term: Mutex::new(term),
            processor: Mutex::new(Processor::new()),
            shared,
            generation,
            cols: Mutex::new(cols),
            rows: Mutex::new(rows),
            osc_tail: Mutex::new(OscCwdScanner::default()),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    fn bump_generation(&self) {
        self.generation.fetch_add(1, Ordering::Release);
    }

    pub fn advance(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let (new_cwd, payloads) = self.osc_tail.lock().feed(bytes);
        if new_cwd.is_some() || !payloads.is_empty() {
            let mut s = self.shared.lock();
            if let Some(cwd) = new_cwd {
                s.cwd = cwd;
            }
            if !payloads.is_empty() {
                s.osc_payloads.extend(payloads);
                if s.osc_payloads.len() > MAX_QUEUED_OSC_PAYLOADS {
                    let drop_n = s.osc_payloads.len() - MAX_QUEUED_OSC_PAYLOADS;
                    s.osc_payloads.drain(..drop_n);
                }
            }
        }
        let mut proc_guard = self.processor.lock();
        let mut term_guard = self.term.lock();
        proc_guard.advance(&mut *term_guard, bytes);
        drop(term_guard);
        drop(proc_guard);
        self.bump_generation();
    }

    pub fn drain_osc_payloads(&self) -> Vec<String> {
        let mut s = self.shared.lock();
        if s.osc_payloads.is_empty() {
            Vec::new()
        } else {
            std::mem::take(&mut s.osc_payloads)
        }
    }

    /// Injects dim preview lines when restoring a workspace snapshot before live shell output.
    pub fn inject_preview_lines(&self, lines: &[String]) {
        if lines.is_empty() {
            return;
        }
        let mut buf = String::from("\x1b[2m");
        for line in lines {
            buf.push_str(line);
            buf.push_str("\r\n");
        }
        buf.push_str(&format!("\x1b[2m{SNAPSHOT_RESTORED_MARKER}\x1b[0m\r\n"));
        self.advance(buf.as_bytes());
    }

    pub fn resize(&self, cols: usize, rows: usize) {
        let cols = cols.max(2);
        let rows = rows.max(2);
        *self.cols.lock() = cols;
        *self.rows.lock() = rows;
        self.term.lock().resize(TermSize { cols, rows });
        self.bump_generation();
    }

    pub fn dimensions(&self) -> (usize, usize) {
        (*self.cols.lock(), *self.rows.lock())
    }

    pub fn mode(&self) -> TermMode {
        *self.term.lock().mode()
    }

    pub fn title(&self) -> String {
        self.shared.lock().title.clone()
    }

    pub fn cwd(&self) -> PathBuf {
        self.shared.lock().cwd.clone()
    }

    pub fn set_cwd(&self, cwd: PathBuf) {
        self.shared.lock().cwd = cwd;
        self.bump_generation();
    }

    pub fn scroll_display(&self, delta: i32) {
        if delta == 0 {
            return;
        }
        let changed = {
            let mut term = self.term.lock();
            let before = term.grid().display_offset();
            term.scroll_display(Scroll::Delta(delta));
            term.grid().display_offset() != before
        };
        if changed {
            self.bump_generation();
        }
    }

    pub fn scroll_to_bottom(&self) {
        let changed = {
            let mut term = self.term.lock();
            let before = term.grid().display_offset();
            if before == 0 {
                false
            } else {
                term.scroll_display(Scroll::Bottom);
                term.grid().display_offset() != before
            }
        };
        if changed {
            self.bump_generation();
        }
    }

    pub fn scroll_to_top(&self) {
        let changed = {
            let mut term = self.term.lock();
            let before = term.grid().display_offset();
            term.scroll_display(Scroll::Top);
            term.grid().display_offset() != before
        };
        if changed {
            self.bump_generation();
        }
    }

    pub fn scroll_to_offset(&self, target_offset: usize) {
        let changed = {
            let mut term = self.term.lock();
            let max_offset = term.grid().history_size();
            let clamped = target_offset.min(max_offset);
            let current = term.grid().display_offset();
            let delta = clamped as i32 - current as i32;
            if delta != 0 {
                term.scroll_display(Scroll::Delta(delta));
                true
            } else {
                false
            }
        };
        if changed {
            self.bump_generation();
        }
    }

    pub fn scroll_to_line(&self, target_line: i32) {
        let changed = {
            let mut term = self.term.lock();
            let rows = term.screen_lines() as i32;
            let max_offset = term.grid().history_size() as i32;
            // Desired offset puts `target_line` near the middle of the viewport.
            let desired = (rows / 2 - target_line).clamp(0, max_offset);
            let current = term.grid().display_offset() as i32;
            let delta = desired - current;
            if delta != 0 {
                term.scroll_display(Scroll::Delta(delta));
                true
            } else {
                false
            }
        };
        if changed {
            self.bump_generation();
        }
    }

    pub fn clear_screen(&self) {
        self.advance(b"\x1b[3J\x1b[2J\x1b[H");
    }

    /// Searches scrollback and active screen for `query`, returning column ranges per grid line.
    pub fn search(&self, query: &str, case_sensitive: bool) -> Vec<SearchMatch> {
        if query.is_empty() {
            return Vec::new();
        }
        let needle = if case_sensitive {
            query.to_string()
        } else {
            query.to_lowercase()
        };
        let needle_chars: Vec<char> = needle.chars().collect();
        if needle_chars.is_empty() {
            return Vec::new();
        }

        let term = self.term.lock();
        let grid = term.grid();
        let screen_lines = grid.screen_lines() as i32;
        let history_lines = grid.history_size() as i32;
        let cols = grid.columns();
        let mut matches = Vec::new();

        for l in (-history_lines)..screen_lines {
            let mut chars = Vec::with_capacity(cols);
            for c in 0..cols {
                let ch = grid[Line(l)][Column(c)].c;
                let normalized = if ch == '\0' { ' ' } else { ch };
                if case_sensitive {
                    chars.push(normalized);
                } else {
                    for lc in normalized.to_lowercase() {
                        chars.push(lc);
                    }
                }
            }
            // Note: map match back cleanly on single-char lowercase (standard CLI/code search).
            if needle_chars.len() > chars.len() {
                continue;
            }
            let mut col = 0usize;
            while col + needle_chars.len() <= cols && col + needle_chars.len() <= chars.len() {
                if chars[col..col + needle_chars.len()] == needle_chars[..] {
                    matches.push(SearchMatch {
                        line: l,
                        start_col: col,
                        end_col: col + needle_chars.len(),
                    });
                    col += needle_chars.len();
                } else {
                    col += 1;
                }
            }
        }
        matches
    }

    pub fn start_selection(&self, col: usize, row: usize, kind: SelectionType, side: Side) {
        let mut term = self.term.lock();
        let offset = term.grid().display_offset() as i32;
        let point = Point::new(Line(row as i32 - offset), Column(col));
        term.selection = Some(Selection::new(kind, point, side));
        drop(term);
        self.bump_generation();
    }

    pub fn update_selection(&self, col: usize, row: usize, side: Side) {
        let updated = {
            let mut term = self.term.lock();
            let offset = term.grid().display_offset() as i32;
            let point = Point::new(Line(row as i32 - offset), Column(col));
            if let Some(sel) = term.selection.as_mut() {
                sel.update(point, side);
                true
            } else {
                false
            }
        };
        if updated {
            self.bump_generation();
        }
    }

    pub fn clear_selection(&self) {
        let cleared = {
            let mut term = self.term.lock();
            if term.selection.is_some() {
                term.selection = None;
                true
            } else {
                false
            }
        };
        if cleared {
            self.bump_generation();
        }
    }

    pub fn has_selection(&self) -> bool {
        let term = self.term.lock();
        term.selection.as_ref().is_some_and(|sel| !sel.is_empty())
            && term.selection_to_string().is_some_and(|s| !s.is_empty())
    }

    pub fn selected_text(&self) -> Option<String> {
        let term = self.term.lock();
        term.selection_to_string().filter(|s| !s.is_empty())
    }

    /// Detects an HTTP(S) URL or existing local file/directory path under `(col, row)`.
    pub fn link_at(&self, col: usize, row: usize) -> Option<HoveredLink> {
        let cwd = self.cwd();
        let term = self.term.lock();
        let grid = term.grid();
        let screen_lines = grid.screen_lines() as i32;
        let history_lines = grid.history_size() as i32;
        let cols = grid.columns();
        let display_offset = grid.display_offset() as i32;
        let grid_line = row as i32 - display_offset;

        if grid_line < -history_lines || grid_line >= screen_lines || col >= cols {
            return None;
        }

        let chars: Vec<char> = (0..cols)
            .map(|c| {
                let ch = grid[Line(grid_line)][Column(c)].c;
                if ch == '\0' { ' ' } else { ch }
            })
            .collect();

        if chars[col].is_whitespace() {
            return None;
        }

        let mut start = col;
        while start > 0 && !chars[start - 1].is_whitespace() {
            start -= 1;
        }
        let mut end = col + 1;
        while end < cols && !chars[end].is_whitespace() {
            end += 1;
        }

        // Trim wrapping quotes and brackets.
        while start < end && matches!(chars[start], '"' | '\'' | '`' | '(' | '[' | '<' | '{') {
            start += 1;
        }
        while end > start
            && matches!(
                chars[end - 1],
                '"' | '\'' | '`' | ')' | ']' | '>' | '}' | '.' | ',' | ';' | ':'
            )
        {
            end -= 1;
        }

        if start >= end || col < start || col >= end {
            return None;
        }

        let token: String = chars[start..end].iter().collect();
        if (token.starts_with("https://") || token.starts_with("http://")) && token.len() > 10 {
            return Some(HoveredLink {
                line: grid_line,
                start_col: start,
                end_col: end,
                target: LinkTarget::Url(token),
            });
        }

        let path_part = strip_line_col_suffix(&token);
        let looks_like_path = path_part.contains('\\')
            || path_part.contains('/')
            || (path_part.len() >= 2 && path_part.as_bytes()[1] == b':');
        if !looks_like_path || path_part.len() < 2 {
            return None;
        }

        let raw_path = PathBuf::from(path_part);
        let candidate = if raw_path.is_absolute() {
            raw_path
        } else {
            cwd.join(raw_path)
        };
        if candidate.exists() {
            return Some(HoveredLink {
                line: grid_line,
                start_col: start,
                end_col: end,
                target: LinkTarget::Path(candidate),
            });
        }
        None
    }

    pub fn scrollback_lines(&self, max_lines: usize) -> Vec<String> {
        let term = self.term.lock();
        let grid = term.grid();
        let screen_lines = grid.screen_lines() as i32;
        let history_lines = grid.history_size() as i32;
        let start_line = (-history_lines).max(screen_lines - max_lines as i32);
        let cols = grid.columns();
        let mut out = Vec::new();
        for l in start_line..screen_lines {
            let mut s = String::new();
            for c in 0..cols {
                let ch = grid[Line(l)][Column(c)].c;
                if ch != '\0' {
                    s.push(ch);
                }
            }
            let trimmed = s.trim_end().to_string();
            if trimmed.trim() != SNAPSHOT_RESTORED_MARKER {
                out.push(trimmed);
            }
        }
        while out.last().is_some_and(|l| l.is_empty()) {
            out.pop();
        }
        out
    }

    pub fn snapshot(&self, theme: &ThemeConfig) -> RenderSnapshot {
        let mut snap = RenderSnapshot::default();
        self.snapshot_into(&theme.resolved_palette(), &mut snap);
        snap
    }

    /// Populates `out` in-place using a precomputed palette to avoid per-frame hex parsing
    /// and heap reallocations.
    pub fn snapshot_into(&self, palette: &ResolvedThemePalette, out: &mut RenderSnapshot) {
        let default_fg = palette.foreground;
        let default_bg = palette.background;
        let sel_bg = palette.selection_bg;
        let blank_cell = RenderCell {
            ch: ' ',
            fg: default_fg,
            bg: default_bg,
            flags: CellFlags::default(),
        };

        let term = self.term.lock();
        let history_size = term.grid().history_size();
        let content = term.renderable_content();
        let cols = term.columns();
        let rows = term.screen_lines();
        let colors = content.colors;
        let display_offset = content.display_offset;
        let selection = content.selection;

        let total = cols * rows;
        if out.cells.len() == total {
            out.cells.fill(blank_cell);
        } else {
            out.cells.clear();
            out.cells.resize(total, blank_cell);
        }

        for indexed in content.display_iter {
            let row_idx = (indexed.point.line.0 + display_offset as i32) as isize;
            let col_idx = indexed.point.column.0;
            if row_idx < 0 || row_idx >= rows as isize || col_idx >= cols {
                continue;
            }
            let idx = (row_idx as usize) * cols + col_idx;
            let cell = indexed.cell;
            let flags = cell.flags;

            let selected = selection
                .as_ref()
                .is_some_and(|sel| sel.contains(indexed.point));

            if flags.is_empty()
                && !selected
                && cell.fg == Color::Named(NamedColor::Foreground)
                && cell.bg == Color::Named(NamedColor::Background)
            {
                let ch = if cell.c == '\0' { ' ' } else { cell.c };
                if ch != ' ' {
                    out.cells[idx].ch = ch;
                }
                continue;
            }

            let mut fg = resolve_color(cell.fg, colors, palette, true);
            let mut bg = resolve_color(cell.bg, colors, palette, false);

            if flags.contains(Flags::DIM) {
                fg = [
                    (fg[0] as u16 * 65 / 100) as u8,
                    (fg[1] as u16 * 65 / 100) as u8,
                    (fg[2] as u16 * 65 / 100) as u8,
                ];
            }
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if selected {
                bg = sel_bg;
            }

            out.cells[idx] = RenderCell {
                ch: if cell.c == '\0' { ' ' } else { cell.c },
                fg,
                bg,
                flags: CellFlags {
                    bold: flags.contains(Flags::BOLD),
                    italic: flags.contains(Flags::ITALIC),
                    underline: flags.contains(Flags::UNDERLINE)
                        || flags.contains(Flags::DOUBLE_UNDERLINE)
                        || flags.contains(Flags::UNDERCURL),
                    strikeout: flags.contains(Flags::STRIKEOUT),
                    dim: flags.contains(Flags::DIM),
                    inverse: flags.contains(Flags::INVERSE),
                    wide: flags.contains(Flags::WIDE_CHAR),
                    wide_spacer: flags.contains(Flags::WIDE_CHAR_SPACER),
                    selected,
                },
            };
        }

        let cursor_point = content.cursor.point;
        let cursor_line = cursor_point.line.0 + display_offset as i32;
        let visible = cursor_line >= 0
            && cursor_line < rows as i32
            && !matches!(content.cursor.shape, CursorShape::Hidden);

        let shape = match content.cursor.shape {
            CursorShape::Block | CursorShape::Hidden => CursorShapeSnapshot::Block,
            CursorShape::Underline => CursorShapeSnapshot::Underline,
            CursorShape::Beam => CursorShapeSnapshot::Beam,
            CursorShape::HollowBlock => CursorShapeSnapshot::HollowBlock,
        };
        drop(term);

        let shared = self.shared.lock();
        out.cols = cols;
        out.rows = rows;
        out.cursor = CursorSnapshot {
            col: cursor_point.column.0.min(cols.saturating_sub(1)),
            line: cursor_line.max(0) as usize,
            shape,
            visible,
        };
        out.display_offset = display_offset;
        out.history_size = history_size;
        out.title.clear();
        out.title.push_str(&shared.title);
        if out.cwd != shared.cwd {
            out.cwd = shared.cwd.clone();
        }
    }
}

fn strip_line_col_suffix(s: &str) -> &str {
    let min_prefix = if s.len() >= 2 && s.as_bytes()[1] == b':' {
        2
    } else {
        0
    };
    let mut cur = s;
    for _ in 0..2 {
        if let Some(pos) = cur.rfind(':') {
            if pos >= min_prefix && cur[pos + 1..].bytes().all(|b| b.is_ascii_digit()) && pos + 1 < cur.len() {
                cur = &cur[..pos];
                continue;
            }
        }
        break;
    }
    cur
}

fn resolve_color(
    color: Color,
    colors: &Colors,
    palette: &ResolvedThemePalette,
    is_fg: bool,
) -> [u8; 3] {
    match color {
        Color::Spec(Rgb { r, g, b }) => [r, g, b],
        Color::Indexed(idx) => {
            if let Some(Rgb { r, g, b }) = colors[idx as usize] {
                return [r, g, b];
            }
            if (idx as usize) < 16 {
                return palette.ansi[idx as usize];
            }
            xterm_256_color(idx)
        }
        Color::Named(named) => {
            if let Some(Rgb { r, g, b }) = colors[named] {
                return [r, g, b];
            }
            match named {
                NamedColor::Foreground => palette.foreground,
                NamedColor::Background => palette.background,
                NamedColor::Cursor => palette.cursor,
                NamedColor::Black => palette.ansi[0],
                NamedColor::Red => palette.ansi[1],
                NamedColor::Green => palette.ansi[2],
                NamedColor::Yellow => palette.ansi[3],
                NamedColor::Blue => palette.ansi[4],
                NamedColor::Magenta => palette.ansi[5],
                NamedColor::Cyan => palette.ansi[6],
                NamedColor::White => palette.ansi[7],
                NamedColor::BrightBlack => palette.ansi[8],
                NamedColor::BrightRed => palette.ansi[9],
                NamedColor::BrightGreen => palette.ansi[10],
                NamedColor::BrightYellow => palette.ansi[11],
                NamedColor::BrightBlue => palette.ansi[12],
                NamedColor::BrightMagenta => palette.ansi[13],
                NamedColor::BrightCyan => palette.ansi[14],
                NamedColor::BrightWhite => palette.ansi[15],
                NamedColor::DimForeground => {
                    let c = palette.foreground;
                    [(c[0] * 2 / 3), (c[1] * 2 / 3), (c[2] * 2 / 3)]
                }
                _ => {
                    if is_fg {
                        palette.foreground
                    } else {
                        palette.background
                    }
                }
            }
        }
    }
}

fn xterm_256_color(idx: u8) -> [u8; 3] {
    if (16..=231).contains(&idx) {
        let i = idx - 16;
        let r = i / 36;
        let g = (i % 36) / 6;
        let b = i % 6;
        let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
        [level(r), level(g), level(b)]
    } else if idx >= 232 {
        let shade = 8 + (idx - 232) * 10;
        [shade, shade, shade]
    } else {
        [200, 200, 200]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc_cwd_scanner_parses_9_9_and_7() {
        let mut scanner = OscCwdScanner::default();
        assert_eq!(
            scanner.feed(b"\x1b]9;9;C:\\Projects\\aeterm\x07"),
            (Some(PathBuf::from(r"C:\Projects\aeterm")), Vec::new())
        );
        assert_eq!(
            scanner.feed(b"\x1b]7;file://DESKTOP/C:/Users/demo%20user\x1b\\"),
            (Some(PathBuf::from(r"C:\Users\demo user")), Vec::new())
        );
    }

    #[test]
    fn osc_cwd_scanner_strips_quotes_from_pwsh_osc_9_9() {
        let mut scanner = OscCwdScanner::default();
        assert_eq!(
            scanner.feed(b"\x1b]9;9;\"C:\\Projects\\aeterm\"\x07"),
            (Some(PathBuf::from(r"C:\Projects\aeterm")), Vec::new())
        );
    }

    #[test]
    fn osc_scanner_captures_agent_signals_alongside_cwd() {
        let mut scanner = OscCwdScanner::default();
        let stream = concat!(
            "\x1b]9;9;C:\\Projects\\aeterm\x07",
            "\x1b]9;Approval needed\x07",
            "\x1b]133;C\x07",
            "\x1b]133;D;0\x1b\\"
        );
        let (cwd, payloads) = scanner.feed(stream.as_bytes());
        assert_eq!(cwd, Some(PathBuf::from(r"C:\Projects\aeterm")));
        assert_eq!(
            payloads,
            vec!["9;Approval needed", "133;C", "133;D;0"]
        );
    }

    #[test]
    fn search_finds_case_sensitive_and_insensitive_matches() {
        let session = TerminalSession::new(
            SessionId::new(),
            40,
            6,
            100,
            "test".into(),
            PathBuf::from("."),
            Arc::new(|_| {}),
            Arc::new(|| {}),
            Arc::new(|_| {}),
        );
        session.advance(b"Hello World\r\nhello rust\r\n");
        let insensitive = session.search("hello", false);
        assert_eq!(insensitive.len(), 2);
        let sensitive = session.search("Hello", true);
        assert_eq!(sensitive.len(), 1);
        assert_eq!(sensitive[0].start_col, 0);
        assert_eq!(sensitive[0].end_col, 5);
    }

    fn make_test_session(cols: usize, rows: usize) -> TerminalSession {
        TerminalSession::new(
            SessionId::new(),
            cols,
            rows,
            100,
            "test".into(),
            PathBuf::from("."),
            Arc::new(|_| {}),
            Arc::new(|| {}),
            Arc::new(|_| {}),
        )
    }

    #[test]
    fn bare_click_is_not_active_selection() {
        let session = make_test_session(40, 6);
        session.advance(b"Hello World\r\n");
        session.start_selection(2, 0, SelectionType::Simple, Side::Left);
        assert!(!session.has_selection());
        assert_eq!(session.selected_text(), None);
    }

    #[test]
    fn drag_selection_left_to_right_and_right_to_left() {
        let session = make_test_session(40, 6);
        session.advance(b"Hello World\r\n");

        session.start_selection(0, 0, SelectionType::Simple, Side::Left);
        session.update_selection(4, 0, Side::Right);
        assert!(session.has_selection());
        assert_eq!(session.selected_text().as_deref(), Some("Hello"));

        session.start_selection(10, 0, SelectionType::Simple, Side::Right);
        session.update_selection(6, 0, Side::Left);
        assert!(session.has_selection());
        assert_eq!(session.selected_text().as_deref(), Some("World"));
    }

    #[test]
    fn semantic_lines_and_block_selections() {
        let session = make_test_session(40, 6);
        session.advance(b"alpha beta gamma\r\n01234 67890\r\n");

        session.start_selection(7, 0, SelectionType::Semantic, Side::Left);
        assert!(session.has_selection());
        assert_eq!(session.selected_text().as_deref(), Some("beta"));

        session.start_selection(2, 0, SelectionType::Lines, Side::Left);
        assert!(session.has_selection());
        assert_eq!(
            session.selected_text().as_deref(),
            Some("alpha beta gamma\n")
        );

        session.start_selection(0, 0, SelectionType::Block, Side::Left);
        session.update_selection(4, 1, Side::Right);
        assert!(session.has_selection());
        assert_eq!(session.selected_text().as_deref(), Some("alpha\n01234"));
    }

    #[test]
    fn scrollback_selection_respects_display_offset() {
        let session = make_test_session(40, 3);
        session.advance(b"line0\r\nline1\r\nline2\r\nline3\r\nline4\r\n");
        session.scroll_display(3);
        session.start_selection(0, 0, SelectionType::Simple, Side::Left);
        session.update_selection(4, 0, Side::Right);
        assert!(session.has_selection());
        assert_eq!(session.selected_text().as_deref(), Some("line0"));
    }

    #[test]
    fn scroll_to_top_and_bottom_round_trip() {
        let session = make_test_session(40, 3);
        let theme = ThemeConfig::obsidian();
        session.advance(b"l0\r\nl1\r\nl2\r\nl3\r\nl4\r\nl5\r\n");
        assert!(session.snapshot(&theme).history_size > 0);
        session.scroll_to_top();
        let at_top = session.snapshot(&theme);
        assert_eq!(at_top.display_offset, at_top.history_size);
        session.scroll_display(-1);
        assert_eq!(
            session.snapshot(&theme).display_offset,
            at_top.history_size.saturating_sub(1)
        );
        session.scroll_to_bottom();
        assert_eq!(session.snapshot(&theme).display_offset, 0);
    }

    #[test]
    fn link_at_detects_urls_and_trims_punctuation() {
        let session = make_test_session(80, 6);
        session.advance(b"open (https://example.com/docs/aeterm), ok\r\n");
        let link = session.link_at(10, 0).expect("url link");
        assert_eq!(
            link.target,
            LinkTarget::Url("https://example.com/docs/aeterm".into())
        );
        assert_eq!(link.start_col, 6);
        assert_eq!(link.end_col, 37);
        assert!(session.link_at(0, 0).is_none());
    }

    #[test]
    fn link_at_detects_existing_local_path_and_line_suffix() {
        let dir = std::env::temp_dir().join(format!("aeterm-link-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("demo.rs");
        std::fs::write(&file, "fn main() {}\n").expect("write");

        let session = make_test_session(120, 6);
        session.set_cwd(dir.clone());
        let line = format!("error at {}:12:4\r\n", file.display());
        session.advance(line.as_bytes());
        let link = session.link_at(12, 0).expect("local path link");
        assert_eq!(link.target, LinkTarget::Path(file.clone()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshot_into_reuses_buffer_and_tracks_generation() {
        let session = make_test_session(40, 6);
        let palette = ThemeConfig::obsidian().resolved_palette();
        let g0 = session.generation();
        let mut snap = RenderSnapshot::default();
        session.snapshot_into(&palette, &mut snap);
        assert_eq!(snap.cells.len(), 40 * 6);
        let ptr_before = snap.cells.as_ptr();

        // No-op operations must not bump generation.
        session.scroll_display(0);
        session.scroll_to_bottom();
        session.clear_selection();
        assert_eq!(session.generation(), g0);

        session.advance(b"hello world\r\n");
        let g1 = session.generation();
        assert!(g1 > g0);

        session.snapshot_into(&palette, &mut snap);
        assert_eq!(snap.cells.as_ptr(), ptr_before, "cells Vec must be reused");
        assert_eq!(snap.cells[0].ch, 'h');
        assert_eq!(snap.cells[0].fg, palette.foreground);
        assert_eq!(snap.cells[0].bg, palette.background);
    }
}

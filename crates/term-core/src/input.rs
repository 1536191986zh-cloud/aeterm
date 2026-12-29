use alacritty_terminal::term::TermMode;

#[derive(Debug, Clone, Copy, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Debug, Clone)]
pub enum KeyInput {
    Char(char),
    Text(String),
    Enter,
    Tab,
    Backspace,
    Escape,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    F(u8),
}

/// Encodes a logical key event into VT/ANSI bytes respecting `TermMode`.
pub fn encode_key(key: KeyInput, mods: Modifiers, mode: TermMode) -> Option<Vec<u8>> {
    let app_cursor = mode.contains(TermMode::APP_CURSOR);
    let xterm_mod = xterm_modifier(mods);

    match key {
        KeyInput::Enter => {
            if mods.shift && !mods.ctrl && !mods.alt {
                // CSI u Shift+Enter for AI CLI agents (codex/opencode/claude/agy)
                return Some(b"\x1b[13;2u".to_vec());
            }
            let mut out = Vec::with_capacity(2);
            if mods.alt {
                out.push(0x1b);
            }
            out.push(b'\r');
            Some(out)
        }
        KeyInput::Tab => {
            if mods.shift {
                Some(b"\x1b[Z".to_vec())
            } else {
                Some(vec![b'\t'])
            }
        }
        KeyInput::Backspace => {
            let mut out = Vec::with_capacity(2);
            if mods.alt {
                out.push(0x1b);
            }
            out.push(if mods.ctrl { 0x08 } else { 0x7f });
            Some(out)
        }
        KeyInput::Escape => Some(vec![0x1b]),
        KeyInput::Insert => Some(csi_tilde(2, xterm_mod)),
        KeyInput::Delete => Some(csi_tilde(3, xterm_mod)),
        KeyInput::PageUp => Some(csi_tilde(5, xterm_mod)),
        KeyInput::PageDown => Some(csi_tilde(6, xterm_mod)),
        KeyInput::Home => Some(cursor_home_end('H', app_cursor, xterm_mod)),
        KeyInput::End => Some(cursor_home_end('F', app_cursor, xterm_mod)),
        KeyInput::ArrowUp => Some(cursor_arrow('A', app_cursor, xterm_mod)),
        KeyInput::ArrowDown => Some(cursor_arrow('B', app_cursor, xterm_mod)),
        KeyInput::ArrowRight => Some(cursor_arrow('C', app_cursor, xterm_mod)),
        KeyInput::ArrowLeft => Some(cursor_arrow('D', app_cursor, xterm_mod)),
        KeyInput::F(n) => encode_fn(n, xterm_mod),
        KeyInput::Char(ch) => {
            if mods.ctrl && !mods.alt {
                if let Some(ctrl_byte) = encode_ctrl_char(ch) {
                    return Some(vec![ctrl_byte]);
                }
            }
            let mut out = Vec::with_capacity(5);
            if mods.alt {
                out.push(0x1b);
            }
            if mods.ctrl {
                if let Some(ctrl_byte) = encode_ctrl_char(ch) {
                    out.push(ctrl_byte);
                    return Some(out);
                }
            }
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            Some(out)
        }
        KeyInput::Text(text) => {
            if text.is_empty() {
                None
            } else {
                Some(text.into_bytes())
            }
        }
    }
}

pub fn encode_paste(text: &str, mode: TermMode) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        let mut out = Vec::with_capacity(normalized.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(normalized.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        normalized.into_bytes()
    }
}

/// Encodes SGR mouse event (`\x1b[<button;col;rowM` or `m`). Col/row are 0-based inputs.
pub fn encode_mouse_sgr(button: u8, col: usize, row: usize, pressed: bool) -> Vec<u8> {
    let suffix = if pressed { 'M' } else { 'm' };
    format!("\x1b[<{button};{};{}{suffix}", col + 1, row + 1).into_bytes()
}

fn xterm_modifier(mods: Modifiers) -> Option<u8> {
    let mut code = 1u8;
    if mods.shift {
        code += 1;
    }
    if mods.alt {
        code += 2;
    }
    if mods.ctrl {
        code += 4;
    }
    (code > 1).then_some(code)
}

fn csi_tilde(n: u8, modifier: Option<u8>) -> Vec<u8> {
    match modifier {
        Some(m) => format!("\x1b[{n};{m}~").into_bytes(),
        None => format!("\x1b[{n}~").into_bytes(),
    }
}

fn cursor_arrow(ch: char, app_cursor: bool, modifier: Option<u8>) -> Vec<u8> {
    match modifier {
        Some(m) => format!("\x1b[1;{m}{ch}").into_bytes(),
        None if app_cursor => format!("\x1bO{ch}").into_bytes(),
        None => format!("\x1b[{ch}").into_bytes(),
    }
}

fn cursor_home_end(ch: char, app_cursor: bool, modifier: Option<u8>) -> Vec<u8> {
    match modifier {
        Some(m) => format!("\x1b[1;{m}{ch}").into_bytes(),
        None if app_cursor => format!("\x1bO{ch}").into_bytes(),
        None => format!("\x1b[{ch}").into_bytes(),
    }
}

fn encode_fn(n: u8, modifier: Option<u8>) -> Option<Vec<u8>> {
    match (n, modifier) {
        (1, None) => Some(b"\x1bOP".to_vec()),
        (2, None) => Some(b"\x1bOQ".to_vec()),
        (3, None) => Some(b"\x1bOR".to_vec()),
        (4, None) => Some(b"\x1bOS".to_vec()),
        (1, Some(m)) => Some(format!("\x1b[1;{m}P").into_bytes()),
        (2, Some(m)) => Some(format!("\x1b[1;{m}Q").into_bytes()),
        (3, Some(m)) => Some(format!("\x1b[1;{m}R").into_bytes()),
        (4, Some(m)) => Some(format!("\x1b[1;{m}S").into_bytes()),
        (5, _) => Some(csi_tilde(15, modifier)),
        (6, _) => Some(csi_tilde(17, modifier)),
        (7, _) => Some(csi_tilde(18, modifier)),
        (8, _) => Some(csi_tilde(19, modifier)),
        (9, _) => Some(csi_tilde(20, modifier)),
        (10, _) => Some(csi_tilde(21, modifier)),
        (11, _) => Some(csi_tilde(23, modifier)),
        (12, _) => Some(csi_tilde(24, modifier)),
        _ => None,
    }
}

fn encode_ctrl_char(ch: char) -> Option<u8> {
    match ch {
        '@' | ' ' | '2' => Some(0x00),
        'a'..='z' => Some((ch as u8) - b'a' + 1),
        'A'..='Z' => Some((ch as u8) - b'A' + 1),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '/' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_ctrl_c_and_app_cursor_arrows() {
        assert_eq!(
            encode_key(
                KeyInput::Char('c'),
                Modifiers {
                    ctrl: true,
                    ..Default::default()
                },
                TermMode::empty()
            ),
            Some(vec![0x03])
        );
        assert_eq!(
            encode_key(KeyInput::ArrowUp, Modifiers::default(), TermMode::APP_CURSOR),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            encode_key(KeyInput::ArrowUp, Modifiers::default(), TermMode::empty()),
            Some(b"\x1b[A".to_vec())
        );
    }

    #[test]
    fn bracketed_paste_wraps_payload() {
        assert_eq!(
            encode_paste("echo hi\n", TermMode::BRACKETED_PASTE),
            b"\x1b[200~echo hi\r\x1b[201~".to_vec()
        );
    }

    #[test]
    fn shift_enter_emits_csi_u_newline() {
        assert_eq!(
            encode_key(
                KeyInput::Enter,
                Modifiers {
                    shift: true,
                    ..Default::default()
                },
                TermMode::empty()
            ),
            Some(b"\x1b[13;2u".to_vec())
        );
    }
}

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    #[default]
    Idle,
    Running,
    WaitingApproval,
    Completed,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentProfile {
    pub id: String,
    pub display_name: String,
    pub command_patterns: Vec<String>,
    pub waiting_patterns: Vec<String>,
    pub error_patterns: Vec<String>,
    pub completed_patterns: Vec<String>,
    pub silence_timeout_ms: u64,
}

/// Built-in profiles for commonly used CLI agents (V0.2 wires these into live PTY streams).
pub fn builtin_profiles() -> Vec<AgentProfile> {
    vec![
        AgentProfile {
            id: "codex".into(),
            display_name: "Codex".into(),
            command_patterns: vec![r"\bcodex\b".into()],
            waiting_patterns: vec![
                r"(?i)approve|allow|y/n|press enter|waiting for".into(),
                r"(?i)confirm".into(),
            ],
            error_patterns: vec![r"(?i)\berror:|failed|exception|rate limit".into()],
            completed_patterns: vec![r"(?i)\bdone\b|completed".into()],
            silence_timeout_ms: 4_000,
        },
        AgentProfile {
            id: "opencode".into(),
            display_name: "OpenCode".into(),
            command_patterns: vec![r"\bopencode\b".into()],
            waiting_patterns: vec![r"(?i)approve|permission|allow|y/n".into()],
            error_patterns: vec![r"(?i)\berror\b|failed|timeout".into()],
            completed_patterns: vec![r"(?i)finished|completed".into()],
            silence_timeout_ms: 4_000,
        },
        AgentProfile {
            id: "claude".into(),
            display_name: "Claude Code".into(),
            command_patterns: vec![r"\bclaude\b".into()],
            waiting_patterns: vec![r"(?i)do you want to|allow|approve|\[y/n\]".into()],
            error_patterns: vec![r"(?i)api error|failed|rate limit".into()],
            completed_patterns: vec![r"(?i)completed|done".into()],
            silence_timeout_ms: 4_000,
        },
        AgentProfile {
            id: "agy".into(),
            display_name: "Antigravity".into(),
            command_patterns: vec![r"\bagy\b".into()],
            waiting_patterns: vec![r"(?i)approve|confirm|waiting|y/n".into()],
            error_patterns: vec![r"(?i)\berror\b|failed".into()],
            completed_patterns: vec![r"(?i)completed|done".into()],
            silence_timeout_ms: 4_000,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OscSignal {
    Notify {
        title: Option<String>,
        body: String,
    },
    Cwd(String),
    CommandStart,
    CommandEnd(Option<i32>),
}

/// Parses standard terminal OSC payload (content between `ESC ]` and `BEL`/`ST`).
pub fn parse_osc_sequence(seq: &str) -> Option<OscSignal> {
    if let Some(cwd) = seq.strip_prefix("9;9;") {
        let trimmed = cwd.trim();
        return (!trimmed.is_empty()).then(|| OscSignal::Cwd(trimmed.to_string()));
    }
    if let Some(body) = seq.strip_prefix("9;") {
        let trimmed = body.trim();
        return (!trimmed.is_empty()).then(|| OscSignal::Notify {
            title: None,
            body: trimmed.to_string(),
        });
    }
    if let Some(rest) = seq.strip_prefix("99;") {
        // Kitty desktop notification format: `99;<params>;<body>`
        let body = rest.split_once(';').map(|(_, b)| b).unwrap_or(rest).trim();
        return (!body.is_empty()).then(|| OscSignal::Notify {
            title: None,
            body: body.to_string(),
        });
    }
    if let Some(rest) = seq.strip_prefix("777;notify;") {
        let mut parts = rest.splitn(2, ';');
        let title = parts.next().map(|s| s.to_string());
        let body = parts.next().unwrap_or("").trim().to_string();
        if !body.is_empty() || title.as_deref().is_some_and(|t| !t.is_empty()) {
            return Some(OscSignal::Notify { title, body });
        }
        return None;
    }
    if let Some(rest) = seq.strip_prefix("133;") {
        if rest.starts_with('C') {
            return Some(OscSignal::CommandStart);
        }
        if let Some(d_rest) = rest.strip_prefix('D') {
            let code = d_rest.strip_prefix(';').and_then(|s| s.trim().parse::<i32>().ok());
            return Some(OscSignal::CommandEnd(code));
        }
    }
    None
}

/// Minimal stateful tracker bridging OSC signals and regex/silence heuristics.
pub struct AgentTracker {
    state: AgentState,
    last_output_at: Instant,
    silence_timeout: Duration,
    waiting_regexes: Vec<Regex>,
    error_regexes: Vec<Regex>,
    completed_regexes: Vec<Regex>,
}

impl AgentTracker {
    pub fn from_profile(profile: &AgentProfile) -> Self {
        let compile = |patterns: &[String]| {
            patterns
                .iter()
                .filter_map(|p| Regex::new(p).ok())
                .collect::<Vec<_>>()
        };
        Self {
            state: AgentState::Idle,
            last_output_at: Instant::now(),
            silence_timeout: Duration::from_millis(profile.silence_timeout_ms.max(500)),
            waiting_regexes: compile(&profile.waiting_patterns),
            error_regexes: compile(&profile.error_patterns),
            completed_regexes: compile(&profile.completed_patterns),
        }
    }

    pub fn state(&self) -> AgentState {
        self.state
    }

    pub fn on_osc(&mut self, signal: &OscSignal) {
        match signal {
            OscSignal::CommandStart => {
                self.state = AgentState::Running;
                self.last_output_at = Instant::now();
            }
            OscSignal::CommandEnd(Some(0)) | OscSignal::CommandEnd(None) => {
                self.state = AgentState::Completed;
            }
            OscSignal::CommandEnd(Some(_)) => {
                self.state = AgentState::Error;
            }
            OscSignal::Notify { .. } => {
                self.state = AgentState::WaitingApproval;
            }
            OscSignal::Cwd(_) => {}
        }
    }

    pub fn on_output_line(&mut self, line: &str) {
        self.last_output_at = Instant::now();
        if self.waiting_regexes.iter().any(|r| r.is_match(line)) {
            self.state = AgentState::WaitingApproval;
        } else if self.error_regexes.iter().any(|r| r.is_match(line)) {
            self.state = AgentState::Error;
        } else if self.completed_regexes.iter().any(|r| r.is_match(line)) {
            self.state = AgentState::Completed;
        } else {
            self.state = AgentState::Running;
        }
    }

    pub fn tick(&mut self, now: Instant) {
        if self.state == AgentState::Running
            && now.duration_since(self.last_output_at) >= self.silence_timeout
        {
            self.state = AgentState::Idle;
        }
    }

    pub fn set_state(&mut self, state: AgentState) {
        self.state = state;
        self.last_output_at = Instant::now();
    }
}

const MAX_INPUT_LINE_CHARS: usize = 512;
const MAX_TITLE_CHARS: usize = 48;
const MAX_RECENT_PROMPTS: usize = 5;

/// Extracts a concise, stable task title from a user prompt or command argument.
/// Strips slash-command prefixes (e.g. `/grill-me`), skips pure confirmations, and
/// caps length to 48 characters.
pub fn extract_task_title(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut text = cleaned.trim();
    if text.is_empty() {
        return None;
    }

    if text.starts_with('/') {
        if let Some((_cmd, rest)) = text.split_once(' ') {
            text = rest.trim();
            if text.is_empty() {
                return None;
            }
        } else {
            return None;
        }
    }

    let lower = text.to_lowercase();
    let is_confirmation = matches!(
        lower.as_str(),
        "y" | "n" | "yes" | "no" | "ok" | "okay" | "continue" | "confirm"
            | "确认" | "继续" | "全部确认" | "好" | "好的" | "同意" | "取消" | "重试"
    );
    if is_confirmation {
        return None;
    }

    // Filter short numeric-only replies like "1", "2", "1,2,3", "1, 2".
    if text.chars().count() <= 8
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ',' | '，' | ' ' | '、' | '/'))
    {
        return None;
    }

    Some(truncate_chars(text, MAX_TITLE_CHARS))
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        let trimmed = head.trim_end();
        format!("{trimmed}…")
    } else {
        head
    }
}

fn compact_command(line: &str) -> String {
    let normalized = line.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&normalized, MAX_TITLE_CHARS)
}

fn match_agent_command(line: &str) -> Option<(&'static str, &'static str, Option<String>)> {
    let mut trimmed = line.trim();
    if let Some(after_amp) = trimmed.strip_prefix('&') {
        trimmed = after_amp.trim_start();
    }
    if trimmed.is_empty() {
        return None;
    }

    let (first_raw, rest) = split_first_token(trimmed);
    let base = first_raw
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(first_raw)
        .to_ascii_lowercase();
    let stem = base.strip_suffix(".exe").unwrap_or(&base);

    let (agent_id, display) = match stem {
        "agy" => ("agy", "agy"),
        "claude" => ("claude", "Claude"),
        "codex" => ("codex", "Codex"),
        "opencode" => ("opencode", "OpenCode"),
        _ => return None,
    };

    let inline_prompt = extract_inline_prompt(rest).and_then(|p| extract_task_title(&p));
    Some((agent_id, display, inline_prompt))
}

fn split_first_token(s: &str) -> (&str, &str) {
    let bytes = s.as_bytes();
    if let Some(&quote) = bytes.first().filter(|&&b| b == b'"' || b == b'\'') {
        let mut i = 1;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        let token = &s[1..i];
        let rest = if i + 1 < bytes.len() {
            s[i + 1..].trim_start()
        } else {
            ""
        };
        (token, rest)
    } else if let Some(idx) = s.find(char::is_whitespace) {
        (&s[..idx], s[idx..].trim_start())
    } else {
        (s, "")
    }
}

fn extract_inline_prompt(mut rest: &str) -> Option<String> {
    while !rest.is_empty() {
        let (tok, next) = split_first_token(rest);
        if matches!(tok, "-p" | "--prompt" | "-i" | "--prompt-interactive") {
            let (prompt, _) = split_first_token(next);
            let trimmed = prompt.trim();
            return (!trimmed.is_empty()).then(|| trimmed.to_string());
        }
        rest = next;
    }
    None
}

fn strip_ansi_to_lines(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    // CSI sequence ends with byte in 0x40..=0x7E
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    // OSC sequence ends with BEL (0x07) or ST (ESC \)
                    chars.next();
                    let mut prev_esc = false;
                    for c in chars.by_ref() {
                        if c == '\x07' || (prev_esc && c == '\\') {
                            break;
                        }
                        prev_esc = c == '\x1b';
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if ch == '\r' {
            out.push('\n');
        } else if ch == '\n' || !ch.is_control() {
            out.push(ch);
        }
    }
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn looks_like_shell_prompt(line: &str) -> bool {
    let t = line.trim();
    if t.len() < 4 || t.len() > 260 {
        return false;
    }
    // PowerShell prompt: `PS C:\...>` (optionally nothing after `>`, or trailing cursor space already trimmed)
    if let Some(after_ps) = t.strip_prefix("PS ") {
        if after_ps.ends_with('>') && (after_ps.contains(':') || after_ps.contains('~') || after_ps.contains('\\')) {
            return true;
        }
    }
    // cmd.exe prompt: `C:\path\to\dir>`
    let bytes = t.as_bytes();
    if bytes.len() >= 4
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
        && t.ends_with('>')
        && !t.contains(" -> ")
    {
        return true;
    }
    false
}

/// Zero-config + hook-enhanced per-pane activity tracker.
/// Detects active CLI agent sessions (especially `agy`), locks the first meaningful
/// task title for stability, and reconciles OSC / output / hook lifecycle events.
pub struct PaneActivityAnalyzer {
    agent_id: Option<String>,
    agent_display: Option<String>,
    locked_agent_title: Option<String>,
    active_command: Option<String>,
    conversation_id: Option<String>,
    input_line_buf: String,
    recent_user_prompts: Vec<String>,
    tracker: AgentTracker,
    last_prompt_at: Option<Instant>,
}

impl Default for PaneActivityAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl PaneActivityAnalyzer {
    pub fn new() -> Self {
        let agy_profile = builtin_profiles()
            .into_iter()
            .find(|p| p.id == "agy")
            .expect("built-in agy profile");
        Self {
            agent_id: None,
            agent_display: None,
            locked_agent_title: None,
            active_command: None,
            conversation_id: None,
            input_line_buf: String::new(),
            recent_user_prompts: Vec::new(),
            tracker: AgentTracker::from_profile(&agy_profile),
            last_prompt_at: None,
        }
    }

    pub fn state(&self) -> AgentState {
        self.tracker.state()
    }

    pub fn is_agent_active(&self) -> bool {
        self.agent_id.is_some()
    }

    pub fn agent_label(&self) -> Option<&str> {
        self.agent_display.as_deref()
    }

    pub fn active_command(&self) -> Option<&str> {
        self.active_command.as_deref()
    }

    pub fn conversation_id(&self) -> Option<&str> {
        self.conversation_id.as_deref()
    }

    pub fn suggested_title(&self) -> Option<&str> {
        if self.agent_id.is_some() {
            self.locked_agent_title
                .as_deref()
                .or(self.agent_display.as_deref())
        } else {
            self.active_command.as_deref()
        }
    }

    pub fn last_prompt_at(&self) -> Option<Instant> {
        self.last_prompt_at
    }

    pub fn matches_recent_prompt(&self, text: &str) -> bool {
        let Some(needle) = extract_task_title(text) else {
            return false;
        };
        let needle_lower = needle.to_lowercase();
        self.recent_user_prompts.iter().any(|p| {
            let pl = p.to_lowercase();
            pl == needle_lower || pl.contains(&needle_lower) || needle_lower.contains(&pl)
        })
    }

    pub fn set_demo_state(
        &mut self,
        agent_display: Option<&str>,
        title: Option<&str>,
        state: AgentState,
    ) {
        if let Some(label) = agent_display {
            self.agent_id = Some(label.to_ascii_lowercase());
            self.agent_display = Some(label.to_string());
            self.locked_agent_title = title.map(ToOwned::to_owned);
            self.active_command = None;
        } else {
            self.agent_id = None;
            self.agent_display = None;
            self.locked_agent_title = None;
            self.active_command = title.map(ToOwned::to_owned);
        }
        self.tracker.set_state(state);
    }

    pub fn on_user_text(&mut self, text: &str) {
        for ch in text.chars() {
            match ch {
                '\r' | '\n' => self.on_user_submit(),
                '\x08' | '\x7f' => self.on_user_backspace(),
                '\x03' | '\x15' => self.on_user_cancel(),
                c if !c.is_control()
                    && self.input_line_buf.chars().count() < MAX_INPUT_LINE_CHARS =>
                {
                    self.input_line_buf.push(c);
                }
                _ => {}
            }
        }
    }

    pub fn on_user_backspace(&mut self) {
        self.input_line_buf.pop();
    }

    pub fn on_user_cancel(&mut self) {
        self.input_line_buf.clear();
    }

    pub fn on_user_submit(&mut self) {
        let line = std::mem::take(&mut self.input_line_buf);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }

        if self.agent_id.is_none() {
            if let Some((id, display, inline_prompt)) = match_agent_command(trimmed) {
                self.agent_id = Some(id.to_string());
                self.agent_display = Some(display.to_string());
                self.locked_agent_title = inline_prompt;
                self.conversation_id = None;
                self.active_command = None;
                self.recent_user_prompts.clear();
                self.last_prompt_at = Some(Instant::now());
                if let Some(t) = self.locked_agent_title.clone() {
                    self.record_recent_prompt(&t);
                }
                self.tracker.set_state(AgentState::Running);
                return;
            }

            let first_word = split_first_token(trimmed).0.to_ascii_lowercase();
            let is_trivial = matches!(
                first_word.as_str(),
                "cd" | "cls" | "clear" | "ls" | "dir" | "pwd" | "exit" | "set-location" | "sl"
            );
            if is_trivial {
                self.active_command = None;
                self.tracker.set_state(AgentState::Idle);
            } else {
                self.active_command = Some(compact_command(trimmed));
                self.tracker.set_state(AgentState::Running);
            }
            return;
        }

        let lower = trimmed.to_ascii_lowercase();
        if matches!(lower.as_str(), "/exit" | "/quit" | "exit" | "quit") {
            self.exit_agent_mode();
            return;
        }

        self.last_prompt_at = Some(Instant::now());
        if let Some(title) = extract_task_title(trimmed) {
            self.record_recent_prompt(&title);
            if self.locked_agent_title.is_none() {
                self.locked_agent_title = Some(title);
            }
        }
        self.tracker.set_state(AgentState::Running);
    }

    pub fn on_pty_output(&mut self, bytes: &[u8], osc_payloads: &[String]) {
        for payload in osc_payloads {
            if let Some(sig) = parse_osc_sequence(payload) {
                if matches!(sig, OscSignal::CommandEnd(_)) && self.agent_id.is_none() {
                    self.active_command = None;
                }
                self.tracker.on_osc(&sig);
            }
        }

        if bytes.is_empty() {
            return;
        }

        let lines = strip_ansi_to_lines(bytes);
        if self.agent_id.is_some()
            && lines.len() <= 2
            && lines.iter().any(|l| looks_like_shell_prompt(l))
        {
            self.exit_agent_mode();
            return;
        }

        if self.agent_id.is_some() || self.active_command.is_some() {
            for line in lines {
                self.tracker.on_output_line(&line);
            }
        }
    }

    pub fn on_hook_event(
        &mut self,
        event_name: &str,
        conversation_id: Option<&str>,
        last_user_input: Option<&str>,
        termination_reason: Option<&str>,
        fully_idle: Option<bool>,
    ) {
        self.agent_id = Some("agy".to_string());
        self.agent_display = Some("agy".to_string());
        self.active_command = None;

        if let Some(cid) = conversation_id.filter(|s| !s.trim().is_empty()) {
            if self.conversation_id.as_deref() != Some(cid) {
                self.conversation_id = Some(cid.to_string());
                self.locked_agent_title = None;
            }
        }

        if let Some(prompt) = last_user_input {
            if let Some(title) = extract_task_title(prompt) {
                self.record_recent_prompt(&title);
                if self.locked_agent_title.is_none() {
                    self.locked_agent_title = Some(title);
                }
            }
        }

        match event_name {
            "SessionStart" => self.tracker.set_state(AgentState::Idle),
            "PreInvocation" => self.tracker.set_state(AgentState::Running),
            "Stop" => {
                if termination_reason == Some("ERROR") {
                    self.tracker.set_state(AgentState::Error);
                } else if fully_idle != Some(false) {
                    self.tracker.set_state(AgentState::Completed);
                }
            }
            _ => {}
        }
    }

    pub fn tick(&mut self, now: Instant) {
        self.tracker.tick(now);
    }

    fn exit_agent_mode(&mut self) {
        self.agent_id = None;
        self.agent_display = None;
        self.locked_agent_title = None;
        self.conversation_id = None;
        self.active_command = None;
        self.recent_user_prompts.clear();
        self.tracker.set_state(AgentState::Idle);
    }

    fn record_recent_prompt(&mut self, prompt: &str) {
        if self.recent_user_prompts.last().map(String::as_str) == Some(prompt) {
            return;
        }
        self.recent_user_prompts.push(prompt.to_string());
        if self.recent_user_prompts.len() > MAX_RECENT_PROMPTS {
            self.recent_user_prompts.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_profiles_include_core_agents() {
        let profiles = builtin_profiles();
        let ids: Vec<&str> = profiles.iter().map(|p| p.id.as_str()).collect();
        assert!(ids.contains(&"codex"));
        assert!(ids.contains(&"opencode"));
        assert!(ids.contains(&"claude"));
        assert!(ids.contains(&"agy"));
    }

    #[test]
    fn parses_osc_signals() {
        assert_eq!(
            parse_osc_sequence(r"9;9;C:\Projects\aeterm"),
            Some(OscSignal::Cwd(r"C:\Projects\aeterm".into()))
        );
        assert_eq!(
            parse_osc_sequence("9;Approval required"),
            Some(OscSignal::Notify {
                title: None,
                body: "Approval required".into()
            })
        );
        assert_eq!(
            parse_osc_sequence("99;i=1:d=0;Task finished"),
            Some(OscSignal::Notify {
                title: None,
                body: "Task finished".into()
            })
        );
        assert_eq!(
            parse_osc_sequence("777;notify;Codex;Needs confirmation"),
            Some(OscSignal::Notify {
                title: Some("Codex".into()),
                body: "Needs confirmation".into()
            })
        );
        assert_eq!(parse_osc_sequence("133;C"), Some(OscSignal::CommandStart));
        assert_eq!(
            parse_osc_sequence("133;D;0"),
            Some(OscSignal::CommandEnd(Some(0)))
        );
        assert_eq!(
            parse_osc_sequence("133;D;1"),
            Some(OscSignal::CommandEnd(Some(1)))
        );
    }

    #[test]
    fn tracker_transitions_with_osc_and_rules() {
        let codex = builtin_profiles()
            .into_iter()
            .find(|p| p.id == "codex")
            .unwrap();
        let mut tracker = AgentTracker::from_profile(&codex);
        tracker.on_osc(&OscSignal::CommandStart);
        assert_eq!(tracker.state(), AgentState::Running);
        tracker.on_output_line("Do you want to approve this command? [y/n]");
        assert_eq!(tracker.state(), AgentState::WaitingApproval);
        tracker.on_osc(&OscSignal::CommandEnd(Some(0)));
        assert_eq!(tracker.state(), AgentState::Completed);
    }

    #[test]
    fn extract_task_title_cleans_slash_prefix_and_skips_confirmations() {
        assert_eq!(
            extract_task_title("/grill-me   左侧工具区\t交互优化 "),
            Some("左侧工具区 交互优化".into())
        );
        assert_eq!(extract_task_title("/compact"), None);
        assert_eq!(extract_task_title("/help"), None);
        assert_eq!(extract_task_title("确认"), None);
        assert_eq!(extract_task_title("继续"), None);
        assert_eq!(extract_task_title("yes"), None);
        assert_eq!(extract_task_title("1, 2, 3"), None);
        assert_eq!(extract_task_title("   "), None);

        let long = "这是一段非常非常长的测试标题用于验证超过四十八个字符时是否会正确截断并且不会破坏中文字符边界一二三四五六七八九十";
        let truncated = extract_task_title(long).expect("truncated");
        assert!(truncated.ends_with('…'));
        assert!(truncated.chars().count() <= MAX_TITLE_CHARS + 1);
    }

    #[test]
    fn analyzer_starts_agy_and_locks_first_task_title() {
        let mut a = PaneActivityAnalyzer::new();
        a.on_user_text("agy\r");
        assert!(a.is_agent_active());
        assert_eq!(a.agent_label(), Some("agy"));
        assert_eq!(a.suggested_title(), Some("agy"));
        assert_eq!(a.state(), AgentState::Running);

        // Slash-only command and short confirmation do not lock the title.
        a.on_user_text("/compact\r");
        assert_eq!(a.suggested_title(), Some("agy"));
        a.on_user_text("确认\r");
        assert_eq!(a.suggested_title(), Some("agy"));

        // First meaningful prompt locks the title.
        a.on_user_text("/grill-me 左侧工具区交互优化\r");
        assert_eq!(a.suggested_title(), Some("左侧工具区交互优化"));
        assert!(a.matches_recent_prompt("左侧工具区交互优化"));

        // Subsequent follow-up prompts do not overwrite the locked title.
        a.on_user_text("顺便修复另一个小问题\r");
        assert_eq!(a.suggested_title(), Some("左侧工具区交互优化"));
        assert!(a.matches_recent_prompt("顺便修复另一个小问题"));
    }

    #[test]
    fn analyzer_parses_inline_agy_prompt_and_releases_on_shell_prompt() {
        let mut a = PaneActivityAnalyzer::new();
        a.on_user_text("agy.exe -i \"Refactor sidebar cards\"\r");
        assert!(a.is_agent_active());
        assert_eq!(a.suggested_title(), Some("Refactor sidebar cards"));

        // Returning to PowerShell prompt exits agent mode and clears locked title.
        a.on_pty_output(b"\x1b[32mPS C:\\Projects\\aeterm>\x1b[0m", &[]);
        assert!(!a.is_agent_active());
        assert_eq!(a.suggested_title(), None);
        assert_eq!(a.state(), AgentState::Idle);
    }

    #[test]
    fn analyzer_handles_exit_command_and_backspace_and_cancel() {
        let mut a = PaneActivityAnalyzer::new();
        a.on_user_text("agz\x08y\r");
        assert!(a.is_agent_active());
        a.on_user_text("ignored\x03");
        a.on_user_text("/exit\r");
        assert!(!a.is_agent_active());
        assert_eq!(a.state(), AgentState::Idle);
    }

    #[test]
    fn analyzer_tracks_normal_command_and_osc_completion() {
        let mut a = PaneActivityAnalyzer::new();
        a.on_user_text("cargo test --workspace\r");
        assert!(!a.is_agent_active());
        assert_eq!(a.suggested_title(), Some("cargo test --workspace"));
        assert_eq!(a.state(), AgentState::Running);

        a.on_pty_output(b"", &["133;D;0".to_string()]);
        assert_eq!(a.active_command(), None);
        assert_eq!(a.state(), AgentState::Completed);

        a.on_user_text("cd crates\r");
        assert_eq!(a.active_command(), None);
        assert_eq!(a.state(), AgentState::Idle);
    }

    #[test]
    fn analyzer_hook_events_transition_states_and_reset_title_on_new_conversation() {
        let mut a = PaneActivityAnalyzer::new();
        a.on_hook_event("SessionStart", Some("conv-a"), None, None, None);
        assert!(a.is_agent_active());
        assert_eq!(a.conversation_id(), Some("conv-a"));
        assert_eq!(a.state(), AgentState::Idle);

        a.on_hook_event(
            "PreInvocation",
            Some("conv-a"),
            Some("Fix IME cursor alignment"),
            None,
            None,
        );
        assert_eq!(a.state(), AgentState::Running);
        assert_eq!(a.suggested_title(), Some("Fix IME cursor alignment"));

        a.on_hook_event("Stop", Some("conv-a"), None, Some("NO_TOOL_CALL"), Some(true));
        assert_eq!(a.state(), AgentState::Completed);

        a.on_hook_event("Stop", Some("conv-a"), None, Some("ERROR"), Some(true));
        assert_eq!(a.state(), AgentState::Error);

        // New conversation resets locked title and captures the new conversation's prompt.
        a.on_hook_event(
            "PreInvocation",
            Some("conv-b"),
            Some("Redesign sidebar navigation"),
            None,
            None,
        );
        assert_eq!(a.conversation_id(), Some("conv-b"));
        assert_eq!(a.suggested_title(), Some("Redesign sidebar navigation"));
        assert_eq!(a.state(), AgentState::Running);
    }
}

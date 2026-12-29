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
            parse_osc_sequence(r"9;9;D:\zh_project\aeterm"),
            Some(OscSignal::Cwd(r"D:\zh_project\aeterm".into()))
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
}

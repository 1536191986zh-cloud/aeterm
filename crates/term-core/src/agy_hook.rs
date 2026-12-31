use anyhow::{anyhow, Context, Result};
use directories::{BaseDirs, UserDirs};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub const AETERM_PANE_ID_ENV: &str = "AETERM_PANE_ID";
pub const AETERM_HOOK_DIR_ENV: &str = "AETERM_HOOK_DIR";
pub const AGY_HOOK_ENTRY_KEY: &str = "aeterm-status";

const AGY_HOOK_EVENTS: &[&str] = &["SessionStart", "PreInvocation", "Stop"];
const CODEX_HOOK_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PermissionRequest",
    "Stop",
];
const STALE_EVENT_MAX_AGE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookInstallStatus {
    NotInstalled,
    Installed,
    OutdatedPath,
}

fn default_agent_agy() -> String {
    "agy".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgyHookEvent {
    #[serde(default = "default_agent_agy")]
    pub agent: String,
    pub pane_id: Option<String>,
    pub hook_event_name: String,
    pub conversation_id: Option<String>,
    pub last_user_input: Option<String>,
    #[serde(default)]
    pub transcript_path: Option<String>,
    pub cwd: Option<String>,
    pub termination_reason: Option<String>,
    pub fully_idle: Option<bool>,
    pub timestamp_ms: u64,
}

pub type AgentHookEvent = AgyHookEvent;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAgyHookPayload {
    #[serde(default)]
    hook_event_name: String,
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default)]
    last_user_input: Option<String>,
    #[serde(default)]
    transcript_path: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    termination_reason: Option<String>,
    #[serde(default)]
    fully_idle: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct RawCodexHookPayload {
    #[serde(default, alias = "hookEventName")]
    hook_event_name: String,
    #[serde(default, alias = "sessionId")]
    session_id: Option<String>,
    #[serde(default, alias = "transcriptPath")]
    transcript_path: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default, alias = "lastUserInput")]
    prompt: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default, alias = "stopHookActive")]
    stop_hook_active: Option<bool>,
}

pub fn default_hook_events_dir() -> PathBuf {
    BaseDirs::new()
        .map(|b| b.config_dir().join("aeterm").join("agent-events"))
        .unwrap_or_else(|| PathBuf::from("agent-events"))
}

pub fn agy_hooks_json_path() -> Option<PathBuf> {
    UserDirs::new().map(|u| {
        u.home_dir()
            .join(".gemini")
            .join("config")
            .join("hooks.json")
    })
}

pub fn codex_hooks_json_path() -> Option<PathBuf> {
    UserDirs::new().map(|u| u.home_dir().join(".codex").join("hooks.json"))
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn non_empty_trimmed(opt: Option<String>) -> Option<String> {
    opt.filter(|s| !s.trim().is_empty())
}

fn strip_bom_and_trim(raw: &str) -> &str {
    raw.trim_start_matches('\u{feff}').trim()
}

fn write_hook_event(event: &AgyHookEvent, events_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(events_dir)
        .with_context(|| format!("create hook events dir {}", events_dir.display()))?;

    cleanup_stale_events(events_dir, SystemTime::now());

    let file_stem = format!("{:016}-{}", event.timestamp_ms, Uuid::new_v4());
    let final_path = events_dir.join(format!("{file_stem}.json"));
    let tmp_path = events_dir.join(format!("{file_stem}.json.tmp"));
    let body = serde_json::to_vec(event)?;
    std::fs::write(&tmp_path, body)
        .with_context(|| format!("write temp hook event {}", tmp_path.display()))?;
    std::fs::rename(&tmp_path, &final_path)
        .with_context(|| format!("rename hook event {}", final_path.display()))?;
    Ok(())
}

pub fn handle_agy_hook_payload(
    raw_stdin: &str,
    pane_id: Option<String>,
    events_dir: &Path,
) -> Result<()> {
    let trimmed = strip_bom_and_trim(raw_stdin);
    if trimmed.is_empty() {
        return Ok(());
    }
    let payload: RawAgyHookPayload =
        serde_json::from_str(trimmed).context("parse agy hook stdin JSON")?;
    if payload.hook_event_name.trim().is_empty() {
        return Ok(());
    }

    let event = AgyHookEvent {
        agent: "agy".to_string(),
        pane_id: non_empty_trimmed(pane_id),
        hook_event_name: payload.hook_event_name,
        conversation_id: non_empty_trimmed(payload.conversation_id),
        last_user_input: non_empty_trimmed(payload.last_user_input),
        transcript_path: non_empty_trimmed(payload.transcript_path),
        cwd: non_empty_trimmed(payload.cwd),
        termination_reason: non_empty_trimmed(payload.termination_reason),
        fully_idle: payload.fully_idle,
        timestamp_ms: now_unix_ms(),
    };

    write_hook_event(&event, events_dir)
}

pub fn handle_codex_hook_payload(
    raw_stdin: &str,
    event_override: Option<&str>,
    pane_id: Option<String>,
    events_dir: &Path,
) -> Result<()> {
    let trimmed = strip_bom_and_trim(raw_stdin);
    if trimmed.is_empty() {
        return Ok(());
    }
    let payload: RawCodexHookPayload =
        serde_json::from_str(trimmed).context("parse codex hook stdin JSON")?;
    let event_name = if !payload.hook_event_name.trim().is_empty() {
        payload.hook_event_name
    } else if let Some(ov) = event_override.filter(|s| !s.trim().is_empty()) {
        ov.to_string()
    } else {
        return Ok(());
    };

    let termination_reason = non_empty_trimmed(payload.error).or_else(|| non_empty_trimmed(payload.reason));
    let fully_idle = if payload.stop_hook_active == Some(true) {
        Some(false)
    } else {
        Some(true)
    };

    let event = AgyHookEvent {
        agent: "codex".to_string(),
        pane_id: non_empty_trimmed(pane_id),
        hook_event_name: event_name,
        conversation_id: non_empty_trimmed(payload.session_id),
        last_user_input: non_empty_trimmed(payload.prompt),
        transcript_path: non_empty_trimmed(payload.transcript_path),
        cwd: non_empty_trimmed(payload.cwd),
        termination_reason,
        fully_idle,
        timestamp_ms: now_unix_ms(),
    };

    write_hook_event(&event, events_dir)
}

fn cleanup_stale_events(events_dir: &Path, now: SystemTime) {
    let Ok(entries) = std::fs::read_dir(events_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if now.duration_since(modified).unwrap_or_default() > STALE_EVENT_MAX_AGE {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Fail-open CLI entrypoint invoked by `aeterm.exe --agy-hook`.
/// Always emits `{}` on stdout so Antigravity never blocks or errors out.
pub fn handle_cli_agy_hook() {
    let mut raw = String::new();
    let _ = std::io::stdin().read_to_string(&mut raw);
    let pane_id = std::env::var(AETERM_PANE_ID_ENV).ok();
    let events_dir = std::env::var_os(AETERM_HOOK_DIR_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(default_hook_events_dir);
    let _ = handle_agy_hook_payload(&raw, pane_id, &events_dir);
    let mut out = std::io::stdout();
    let _ = out.write_all(b"{}\n");
    let _ = out.flush();
}

/// Fail-open CLI entrypoint invoked by `aeterm.exe --codex-hook`.
/// Always emits `{}` on stdout so Codex never blocks or errors out.
pub fn handle_cli_codex_hook(event_override: Option<String>) {
    let mut raw = String::new();
    let _ = std::io::stdin().read_to_string(&mut raw);
    let pane_id = std::env::var(AETERM_PANE_ID_ENV).ok();
    let events_dir = std::env::var_os(AETERM_HOOK_DIR_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(default_hook_events_dir);
    let _ = handle_codex_hook_payload(&raw, event_override.as_deref(), pane_id, &events_dir);
    let mut out = std::io::stdout();
    let _ = out.write_all(b"{}\n");
    let _ = out.flush();
}

pub struct HookEventsWatcher {
    _watcher: notify::RecommendedWatcher,
}

/// Watches `events_dir` for newly written hook event files without polling.
/// Returns `None` if the OS directory watcher cannot be initialized.
pub fn watch_hook_events_dir(
    events_dir: &Path,
    on_change: impl Fn() + Send + 'static,
) -> Option<HookEventsWatcher> {
    use notify::{Event, RecursiveMode, Watcher};
    let _ = std::fs::create_dir_all(events_dir);
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
        if let Ok(ev) = res {
            if !ev.kind.is_access() {
                on_change();
            }
        }
    })
    .ok()?;
    watcher
        .watch(events_dir, RecursiveMode::NonRecursive)
        .ok()?;
    Some(HookEventsWatcher { _watcher: watcher })
}

pub fn poll_hook_events(dir: &Path) -> Vec<AgyHookEvent> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = read_dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();

    let mut events = Vec::new();
    for path in files {
        let Ok(raw) = std::fs::read(&path) else {
            continue;
        };
        let _ = std::fs::remove_file(&path);
        if let Ok(ev) = serde_json::from_slice::<AgyHookEvent>(&raw) {
            events.push(ev);
        }
    }
    events
}

fn normalize_exe_path(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    let stripped = trimmed
        .strip_prefix(r"\\?\")
        .or_else(|| trimmed.strip_prefix("//?/"))
        .unwrap_or(trimmed);
    stripped.replace('/', "\\").to_lowercase()
}

fn extract_agy_hook_exe(command: &str) -> Option<String> {
    let idx = command.find("--agy-hook")?;
    let before = command[..idx].trim();
    if let Some(quoted) = before.strip_prefix('"') {
        let end = quoted.find('"')?;
        Some(quoted[..end].to_string())
    } else if let Some(quoted) = before.strip_prefix('\'') {
        let end = quoted.find('\'')?;
        Some(quoted[..end].to_string())
    } else {
        (!before.is_empty()).then(|| before.to_string())
    }
}

fn extract_codex_hook_exe(command: &str) -> Option<String> {
    let idx = command.find("--codex-hook")?;
    let before = command[..idx].trim();
    // Preferred PowerShell format: `try { & '<exe>' --codex-hook } catch { }; exit 0`
    if let Some(amp_idx) = before.rfind('&') {
        let after_amp = before[amp_idx + 1..].trim();
        if let Some(rest) = after_amp.strip_prefix('\'') {
            let mut exe = String::new();
            let mut chars = rest.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\'' {
                    if chars.peek() == Some(&'\'') {
                        chars.next();
                        exe.push('\'');
                    } else {
                        break;
                    }
                } else {
                    exe.push(c);
                }
            }
            return (!exe.is_empty()).then_some(exe);
        }
        if let Some(rest) = after_amp.strip_prefix('"') {
            let end = rest.find('"')?;
            return Some(rest[..end].to_string());
        }
        return (!after_amp.is_empty()).then(|| after_amp.to_string());
    }
    if let Some(rest) = before.strip_prefix('"') {
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    } else {
        (!before.is_empty()).then(|| before.to_string())
    }
}

fn format_codex_hook_command(exe_path: &Path) -> String {
    let escaped = exe_path.display().to_string().replace('\'', "''");
    format!("try {{ & '{escaped}' --codex-hook }} catch {{ }}; exit 0")
}

pub fn is_agy_hook_installed(hooks_path: &Path) -> bool {
    let Ok(raw) = std::fs::read(hooks_path) else {
        return false;
    };
    let Ok(val) = serde_json::from_slice::<Value>(&raw) else {
        return false;
    };
    val.as_object()
        .is_some_and(|obj| obj.contains_key(AGY_HOOK_ENTRY_KEY))
}

pub fn agy_hook_status(hooks_path: &Path, current_exe: &Path) -> HookInstallStatus {
    let Ok(raw) = std::fs::read(hooks_path) else {
        return HookInstallStatus::NotInstalled;
    };
    let Ok(val) = serde_json::from_slice::<Value>(&raw) else {
        return HookInstallStatus::NotInstalled;
    };
    let Some(entry) = val.get(AGY_HOOK_ENTRY_KEY).and_then(Value::as_object) else {
        return HookInstallStatus::NotInstalled;
    };

    let current_norm = normalize_exe_path(&current_exe.to_string_lossy());
    for event_name in AGY_HOOK_EVENTS {
        let Some(handlers) = entry.get(*event_name).and_then(Value::as_array) else {
            return HookInstallStatus::OutdatedPath;
        };
        let has_matching = handlers.iter().any(|h| {
            h.get("command")
                .and_then(Value::as_str)
                .and_then(extract_agy_hook_exe)
                .is_some_and(|exe| normalize_exe_path(&exe) == current_norm)
        });
        if !has_matching {
            return HookInstallStatus::OutdatedPath;
        }
    }
    HookInstallStatus::Installed
}

pub fn codex_hook_status(hooks_path: &Path, current_exe: &Path) -> HookInstallStatus {
    let Ok(raw) = std::fs::read(hooks_path) else {
        return HookInstallStatus::NotInstalled;
    };
    let Ok(val) = serde_json::from_slice::<Value>(&raw) else {
        return HookInstallStatus::NotInstalled;
    };
    let Some(hooks_obj) = val.get("hooks").and_then(Value::as_object) else {
        return HookInstallStatus::NotInstalled;
    };

    let current_norm = normalize_exe_path(&current_exe.to_string_lossy());
    let mut found_any = false;
    let mut all_events_match = true;

    for (event_name, groups_val) in hooks_obj {
        let Some(groups) = groups_val.as_array() else {
            continue;
        };
        for group in groups {
            if let Some(handlers) = group.get("hooks").and_then(Value::as_array) {
                for h in handlers {
                    if let Some(cmd) = h.get("command").and_then(Value::as_str) {
                        if cmd.contains("--codex-hook") {
                            found_any = true;
                            if !CODEX_HOOK_EVENTS.contains(&event_name.as_str()) {
                                continue;
                            }
                            if extract_codex_hook_exe(cmd)
                                .is_none_or(|exe| normalize_exe_path(&exe) != current_norm)
                            {
                                all_events_match = false;
                            }
                        }
                    }
                }
            }
        }
    }

    if !found_any {
        return HookInstallStatus::NotInstalled;
    }

    for event_name in CODEX_HOOK_EVENTS {
        let Some(groups) = hooks_obj.get(*event_name).and_then(Value::as_array) else {
            return HookInstallStatus::OutdatedPath;
        };
        let has_matching = groups.iter().any(|group| {
            group
                .get("hooks")
                .and_then(Value::as_array)
                .is_some_and(|handlers| {
                    handlers.iter().any(|h| {
                        h.get("command")
                            .and_then(Value::as_str)
                            .filter(|cmd| cmd.contains("--codex-hook"))
                            .and_then(extract_codex_hook_exe)
                            .is_some_and(|exe| normalize_exe_path(&exe) == current_norm)
                    })
                })
        });
        if !has_matching {
            return HookInstallStatus::OutdatedPath;
        }
    }

    if all_events_match {
        HookInstallStatus::Installed
    } else {
        HookInstallStatus::OutdatedPath
    }
}

fn read_json_object(hooks_path: &Path) -> Result<Value> {
    if hooks_path.exists() {
        let raw = std::fs::read(hooks_path)
            .with_context(|| format!("read hooks file {}", hooks_path.display()))?;
        let raw_text = String::from_utf8_lossy(&raw);
        let text = strip_bom_and_trim(&raw_text);
        let parsed: Value = if text.is_empty() {
            json!({})
        } else {
            serde_json::from_str(text)
                .with_context(|| format!("parse existing hooks JSON {}", hooks_path.display()))?
        };
        if !parsed.is_object() {
            return Err(anyhow!(
                "existing hooks file {} root must be a JSON object",
                hooks_path.display()
            ));
        }
        Ok(parsed)
    } else {
        Ok(json!({}))
    }
}

fn write_json_atomic(path: &Path, val: &Value) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("create hooks config dir {}", parent.display()))?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(val)?;
    std::fs::write(&tmp_path, body)
        .with_context(|| format!("write temp hooks file {}", tmp_path.display()))?;
    std::fs::rename(&tmp_path, path)
        .with_context(|| format!("rename hooks file {}", path.display()))?;
    Ok(())
}

pub fn install_agy_hook(hooks_path: &Path, exe_path: &Path) -> Result<()> {
    let mut root = read_json_object(hooks_path)?;

    let cmd = format!("\"{}\" --agy-hook", exe_path.display());
    let entry = json!({
        "SessionStart": [{
            "type": "command",
            "command": cmd,
            "timeout": 5
        }],
        "PreInvocation": [{
            "type": "command",
            "command": cmd,
            "timeout": 5
        }],
        "Stop": [{
            "type": "command",
            "command": cmd,
            "timeout": 5
        }]
    });

    if let Some(obj) = root.as_object_mut() {
        obj.insert(AGY_HOOK_ENTRY_KEY.to_string(), entry);
    }
    write_json_atomic(hooks_path, &root)
}

pub fn uninstall_agy_hook(hooks_path: &Path) -> Result<()> {
    if !hooks_path.exists() {
        return Ok(());
    }
    let mut root = read_json_object(hooks_path)?;
    let Some(obj) = root.as_object_mut() else {
        return Err(anyhow!(
            "existing hooks file {} root must be a JSON object",
            hooks_path.display()
        ));
    };
    obj.remove(AGY_HOOK_ENTRY_KEY);
    write_json_atomic(hooks_path, &root)
}

fn is_aeterm_codex_handler(handler: &Value) -> bool {
    handler
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|cmd| cmd.contains("--codex-hook"))
}

fn strip_aeterm_codex_handlers(hooks_obj: &mut Map<String, Value>) {
    let mut empty_event_keys = Vec::new();
    for (event_name, groups_val) in hooks_obj.iter_mut() {
        let Some(groups) = groups_val.as_array_mut() else {
            continue;
        };
        groups.retain_mut(|group| {
            let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            handlers.retain(|h| !is_aeterm_codex_handler(h));
            !handlers.is_empty()
        });
        if groups.is_empty() {
            empty_event_keys.push(event_name.clone());
        }
    }
    for key in empty_event_keys {
        hooks_obj.remove(&key);
    }
}

pub fn install_codex_hook(hooks_path: &Path, exe_path: &Path) -> Result<()> {
    let mut root = read_json_object(hooks_path)?;
    let root_obj = root
        .as_object_mut()
        .ok_or_else(|| anyhow!("hooks root must be an object"))?;

    let hooks_val = root_obj.entry("hooks").or_insert_with(|| json!({}));
    let hooks_obj = hooks_val
        .as_object_mut()
        .ok_or_else(|| anyhow!("codex hooks.json 'hooks' field must be an object"))?;

    strip_aeterm_codex_handlers(hooks_obj);

    let cmd = format_codex_hook_command(exe_path);
    for event_name in CODEX_HOOK_EVENTS {
        let arr = hooks_obj
            .entry((*event_name).to_string())
            .or_insert_with(|| json!([]));
        let groups = arr
            .as_array_mut()
            .ok_or_else(|| anyhow!("codex hooks.json 'hooks.{event_name}' must be an array"))?;
        let group = if *event_name == "SessionStart" {
            json!({
                "matcher": "startup|resume|clear|compact",
                "hooks": [{
                    "type": "command",
                    "command": cmd,
                    "timeout": 5
                }]
            })
        } else {
            json!({
                "hooks": [{
                    "type": "command",
                    "command": cmd,
                    "timeout": 5
                }]
            })
        };
        groups.push(group);
    }

    write_json_atomic(hooks_path, &root)
}

pub fn uninstall_codex_hook(hooks_path: &Path) -> Result<()> {
    if !hooks_path.exists() {
        return Ok(());
    }
    let mut root = read_json_object(hooks_path)?;
    if let Some(hooks_obj) = root.get_mut("hooks").and_then(Value::as_object_mut) {
        strip_aeterm_codex_handlers(hooks_obj);
    }
    write_json_atomic(hooks_path, &root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_and_uninstall_preserve_existing_hooks() {
        let dir = std::env::temp_dir().join(format!("aeterm-hook-cfg-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let hooks_path = dir.join("hooks.json");

        let existing = json!({
            "lint-checker": {
                "PostToolUse": [{
                    "matcher": "run_command",
                    "hooks": [{ "type": "command", "command": "echo ok" }]
                }]
            }
        });
        std::fs::write(&hooks_path, serde_json::to_vec_pretty(&existing).unwrap())
            .expect("seed existing hooks.json");

        assert!(!is_agy_hook_installed(&hooks_path));

        let exe = Path::new(r"C:\Projects\aeterm\target\release\aeterm.exe");
        install_agy_hook(&hooks_path, exe).expect("install hook");
        assert!(is_agy_hook_installed(&hooks_path));
        assert_eq!(agy_hook_status(&hooks_path, exe), HookInstallStatus::Installed);

        // Re-install is idempotent and preserves unrelated entries.
        install_agy_hook(&hooks_path, exe).expect("re-install hook");
        let after_install: Value =
            serde_json::from_slice(&std::fs::read(&hooks_path).unwrap()).unwrap();
        assert!(after_install.get("lint-checker").is_some());
        let entry = after_install
            .get(AGY_HOOK_ENTRY_KEY)
            .expect("aeterm-status entry");
        assert!(entry.get("SessionStart").is_some());
        assert!(entry.get("PreInvocation").is_some());
        assert!(entry.get("Stop").is_some());

        uninstall_agy_hook(&hooks_path).expect("uninstall hook");
        assert!(!is_agy_hook_installed(&hooks_path));
        assert_eq!(
            agy_hook_status(&hooks_path, exe),
            HookInstallStatus::NotInstalled
        );
        let after_uninstall: Value =
            serde_json::from_slice(&std::fs::read(&hooks_path).unwrap()).unwrap();
        assert!(after_uninstall.get("lint-checker").is_some());
        assert!(after_uninstall.get(AGY_HOOK_ENTRY_KEY).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn agy_hook_status_detects_outdated_path() {
        let dir = std::env::temp_dir().join(format!("aeterm-agy-outdated-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let hooks_path = dir.join("hooks.json");

        let old_exe = Path::new(r"C:\Apps\aeterm-v1.0.0\aeterm.exe");
        let new_exe = Path::new(r"C:\Apps\aeterm-v1.0.4\aeterm.exe");
        install_agy_hook(&hooks_path, old_exe).expect("install old");
        assert_eq!(
            agy_hook_status(&hooks_path, old_exe),
            HookInstallStatus::Installed
        );
        assert_eq!(
            agy_hook_status(&hooks_path, new_exe),
            HookInstallStatus::OutdatedPath
        );
        // Case-insensitive + forward-slash normalization matches.
        assert_eq!(
            agy_hook_status(&hooks_path, Path::new("c:/apps/aeterm-v1.0.0/aeterm.exe")),
            HookInstallStatus::Installed
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn codex_hook_install_update_uninstall_preserves_existing_hooks() {
        let dir = std::env::temp_dir().join(format!("aeterm-codex-cfg-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let hooks_path = dir.join("hooks.json");

        let existing = json!({
            "hooks": {
                "UserPromptSubmit": [{
                    "hooks": [{
                        "type": "command",
                        "command": "codegraph prompt-hook"
                    }]
                }]
            }
        });
        std::fs::write(&hooks_path, serde_json::to_vec_pretty(&existing).unwrap())
            .expect("seed existing codex hooks.json");

        let old_exe = Path::new(r"C:\Apps\aeterm-old\aeterm.exe");
        let new_exe = Path::new(r"C:\Apps\O'Reilly\aeterm.exe");
        assert_eq!(
            codex_hook_status(&hooks_path, old_exe),
            HookInstallStatus::NotInstalled
        );

        install_codex_hook(&hooks_path, old_exe).expect("install codex hook");
        assert_eq!(
            codex_hook_status(&hooks_path, old_exe),
            HookInstallStatus::Installed
        );
        assert_eq!(
            codex_hook_status(&hooks_path, new_exe),
            HookInstallStatus::OutdatedPath
        );

        // Update path with apostrophe in path; verify PowerShell escaping and idempotency.
        install_codex_hook(&hooks_path, new_exe).expect("update codex hook");
        assert_eq!(
            codex_hook_status(&hooks_path, new_exe),
            HookInstallStatus::Installed
        );

        let after_update: Value =
            serde_json::from_slice(&std::fs::read(&hooks_path).unwrap()).unwrap();
        let ups = after_update["hooks"]["UserPromptSubmit"]
            .as_array()
            .expect("ups array");
        assert_eq!(ups.len(), 2, "must preserve codegraph + single aeterm entry");
        assert_eq!(
            ups[0]["hooks"][0]["command"].as_str(),
            Some("codegraph prompt-hook")
        );
        assert_eq!(
            ups[1]["hooks"][0]["command"].as_str(),
            Some("try { & 'C:\\Apps\\O''Reilly\\aeterm.exe' --codex-hook } catch { }; exit 0")
        );

        // Uninstall removes only aeterm entries and prunes empty events.
        uninstall_codex_hook(&hooks_path).expect("uninstall codex hook");
        assert_eq!(
            codex_hook_status(&hooks_path, new_exe),
            HookInstallStatus::NotInstalled
        );
        let after_uninstall: Value =
            serde_json::from_slice(&std::fs::read(&hooks_path).unwrap()).unwrap();
        let hooks = after_uninstall["hooks"].as_object().expect("hooks obj");
        assert!(hooks.get("SessionStart").is_none());
        assert!(hooks.get("PermissionRequest").is_none());
        assert!(hooks.get("Stop").is_none());
        let ups_after = hooks["UserPromptSubmit"].as_array().expect("ups array");
        assert_eq!(ups_after.len(), 1);
        assert_eq!(
            ups_after[0]["hooks"][0]["command"].as_str(),
            Some("codegraph prompt-hook")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hook_payload_round_trips_and_drains_events_dir() {
        let dir = std::env::temp_dir().join(format!("aeterm-hook-ev-{}", Uuid::new_v4()));
        let pane_id = Uuid::new_v4().to_string();

        handle_agy_hook_payload(
            r#"{"hookEventName":"PreInvocation","conversationId":"conv-1","lastUserInput":"Fix sidebar UX","cwd":"C:\\Projects\\aeterm"}"#,
            Some(pane_id.clone()),
            &dir,
        )
        .expect("write event 1");
        std::thread::sleep(Duration::from_millis(2));
        handle_agy_hook_payload(
            r#"{"hookEventName":"Stop","conversationId":"conv-1","terminationReason":"NO_TOOL_CALL","fullyIdle":true}"#,
            Some(pane_id.clone()),
            &dir,
        )
        .expect("write event 2");

        let events = poll_hook_events(&dir);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].agent, "agy");
        assert_eq!(events[0].hook_event_name, "PreInvocation");
        assert_eq!(events[0].pane_id.as_deref(), Some(pane_id.as_str()));
        assert_eq!(events[0].conversation_id.as_deref(), Some("conv-1"));
        assert_eq!(events[0].last_user_input.as_deref(), Some("Fix sidebar UX"));
        assert_eq!(events[1].hook_event_name, "Stop");
        assert_eq!(events[1].fully_idle, Some(true));

        // Events are deleted after polling.
        assert!(poll_hook_events(&dir).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn codex_hook_payload_parses_bom_and_snake_case_events() {
        let dir = std::env::temp_dir().join(format!("aeterm-codex-ev-{}", Uuid::new_v4()));
        let pane_id = Uuid::new_v4().to_string();

        handle_codex_hook_payload(
            "\u{feff}{\"hook_event_name\":\"SessionStart\",\"session_id\":\"thr-1\",\"cwd\":\"C:\\\\Projects\\\\aeterm\",\"transcript_path\":\"C:\\\\codex\\\\rollout.jsonl\"}",
            None,
            Some(pane_id.clone()),
            &dir,
        )
        .expect("session start");
        std::thread::sleep(Duration::from_millis(2));
        handle_codex_hook_payload(
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"thr-1","prompt":"Refactor auth middleware","cwd":"C:\\Projects\\aeterm"}"#,
            None,
            Some(pane_id.clone()),
            &dir,
        )
        .expect("prompt submit");
        std::thread::sleep(Duration::from_millis(2));
        handle_codex_hook_payload(
            r#"{"session_id":"thr-1","cwd":"C:\\Projects\\aeterm"}"#,
            Some("PermissionRequest"),
            Some(pane_id.clone()),
            &dir,
        )
        .expect("permission request");
        std::thread::sleep(Duration::from_millis(2));
        handle_codex_hook_payload(
            r#"{"hook_event_name":"Stop","session_id":"thr-1","stop_hook_active":false}"#,
            None,
            Some(pane_id.clone()),
            &dir,
        )
        .expect("stop");

        let events = poll_hook_events(&dir);
        assert_eq!(events.len(), 4);
        assert_eq!(events[0].agent, "codex");
        assert_eq!(events[0].hook_event_name, "SessionStart");
        assert_eq!(events[0].conversation_id.as_deref(), Some("thr-1"));
        assert_eq!(
            events[0].transcript_path.as_deref(),
            Some(r"C:\codex\rollout.jsonl")
        );
        assert_eq!(events[1].hook_event_name, "UserPromptSubmit");
        assert_eq!(
            events[1].last_user_input.as_deref(),
            Some("Refactor auth middleware")
        );
        assert_eq!(events[2].hook_event_name, "PermissionRequest");
        assert_eq!(events[3].hook_event_name, "Stop");
        assert_eq!(events[3].fully_idle, Some(true));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

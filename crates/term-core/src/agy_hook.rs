use anyhow::{anyhow, Context, Result};
use directories::{BaseDirs, UserDirs};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub const AETERM_PANE_ID_ENV: &str = "AETERM_PANE_ID";
pub const AETERM_HOOK_DIR_ENV: &str = "AETERM_HOOK_DIR";
pub const AGY_HOOK_ENTRY_KEY: &str = "aeterm-status";

const STALE_EVENT_MAX_AGE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgyHookEvent {
    pub pane_id: Option<String>,
    pub hook_event_name: String,
    pub conversation_id: Option<String>,
    pub last_user_input: Option<String>,
    pub cwd: Option<String>,
    pub termination_reason: Option<String>,
    pub fully_idle: Option<bool>,
    pub timestamp_ms: u64,
}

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
    cwd: Option<String>,
    #[serde(default)]
    termination_reason: Option<String>,
    #[serde(default)]
    fully_idle: Option<bool>,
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

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn handle_agy_hook_payload(
    raw_stdin: &str,
    pane_id: Option<String>,
    events_dir: &Path,
) -> Result<()> {
    let trimmed = raw_stdin.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let payload: RawAgyHookPayload =
        serde_json::from_str(trimmed).context("parse agy hook stdin JSON")?;
    if payload.hook_event_name.trim().is_empty() {
        return Ok(());
    }

    let timestamp_ms = now_unix_ms();
    let event = AgyHookEvent {
        pane_id: pane_id.filter(|s| !s.trim().is_empty()),
        hook_event_name: payload.hook_event_name,
        conversation_id: payload.conversation_id.filter(|s| !s.trim().is_empty()),
        last_user_input: payload.last_user_input.filter(|s| !s.trim().is_empty()),
        cwd: payload.cwd.filter(|s| !s.trim().is_empty()),
        termination_reason: payload.termination_reason.filter(|s| !s.trim().is_empty()),
        fully_idle: payload.fully_idle,
        timestamp_ms,
    };

    std::fs::create_dir_all(events_dir)
        .with_context(|| format!("create hook events dir {}", events_dir.display()))?;

    cleanup_stale_events(events_dir, SystemTime::now());

    let file_stem = format!("{timestamp_ms:016}-{}", Uuid::new_v4());
    let final_path = events_dir.join(format!("{file_stem}.json"));
    let tmp_path = events_dir.join(format!("{file_stem}.json.tmp"));
    let body = serde_json::to_vec(&event)?;
    std::fs::write(&tmp_path, body)
        .with_context(|| format!("write temp hook event {}", tmp_path.display()))?;
    std::fs::rename(&tmp_path, &final_path)
        .with_context(|| format!("rename hook event {}", final_path.display()))?;
    Ok(())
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
    let mut root = if hooks_path.exists() {
        let raw = std::fs::read(hooks_path)
            .with_context(|| format!("read hooks file {}", hooks_path.display()))?;
        let parsed: Value = serde_json::from_slice(&raw)
            .with_context(|| format!("parse existing hooks JSON {}", hooks_path.display()))?;
        if !parsed.is_object() {
            return Err(anyhow!(
                "existing hooks file {} root must be a JSON object",
                hooks_path.display()
            ));
        }
        parsed
    } else {
        json!({})
    };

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
    let raw = std::fs::read(hooks_path)
        .with_context(|| format!("read hooks file {}", hooks_path.display()))?;
    let mut root: Value = serde_json::from_slice(&raw)
        .with_context(|| format!("parse existing hooks JSON {}", hooks_path.display()))?;
    let Some(obj) = root.as_object_mut() else {
        return Err(anyhow!(
            "existing hooks file {} root must be a JSON object",
            hooks_path.display()
        ));
    };
    obj.remove(AGY_HOOK_ENTRY_KEY);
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
        let after_uninstall: Value =
            serde_json::from_slice(&std::fs::read(&hooks_path).unwrap()).unwrap();
        assert!(after_uninstall.get("lint-checker").is_some());
        assert!(after_uninstall.get(AGY_HOOK_ENTRY_KEY).is_none());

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
}

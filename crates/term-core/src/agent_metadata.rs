use directories::UserDirs;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_SESSION_TITLE_CHARS: usize = 160;
const HISTORY_TAIL_BYTES: u64 = 64 * 1024;
const MAX_CODEX_ROLLOUT_CANDIDATES: usize = 24;
const DISCOVERY_GRACE_SECS: u64 = 2;

pub fn default_agy_annotations_dir() -> PathBuf {
    UserDirs::new()
        .map(|u| {
            u.home_dir()
                .join(".gemini")
                .join("antigravity-cli")
                .join("annotations")
        })
        .unwrap_or_else(|| PathBuf::from("annotations"))
}

pub fn default_agy_history_path() -> PathBuf {
    UserDirs::new()
        .map(|u| {
            u.home_dir()
                .join(".gemini")
                .join("antigravity-cli")
                .join("history.jsonl")
        })
        .unwrap_or_else(|| PathBuf::from("history.jsonl"))
}

pub fn default_codex_session_index_path() -> PathBuf {
    UserDirs::new()
        .map(|u| u.home_dir().join(".codex").join("session_index.jsonl"))
        .unwrap_or_else(|| PathBuf::from("session_index.jsonl"))
}

pub fn default_codex_sessions_dir() -> PathBuf {
    UserDirs::new()
        .map(|u| u.home_dir().join(".codex").join("sessions"))
        .unwrap_or_else(|| PathBuf::from("sessions"))
}

pub fn normalize_dir_key(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    let stripped = trimmed
        .strip_prefix(r"\\?\")
        .or_else(|| trimmed.strip_prefix("//?/"))
        .unwrap_or(trimmed);
    let unified = stripped.replace('/', "\\");
    let without_trailing = unified.trim_end_matches('\\');
    if without_trailing.len() == 2 && without_trailing.as_bytes()[1] == b':' {
        format!("{}\\", without_trailing.to_lowercase())
    } else {
        without_trailing.to_lowercase()
    }
}

fn clean_title(raw: &str) -> Option<String> {
    let collapsed = raw
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut chars = trimmed.chars();
    let head: String = chars.by_ref().take(MAX_SESSION_TITLE_CHARS).collect();
    if chars.next().is_some() {
        Some(format!("{}…", head.trim_end()))
    } else {
        Some(head)
    }
}

fn is_safe_session_id(session_id: &str) -> bool {
    let s = session_id.trim();
    !s.is_empty() && !s.contains('/') && !s.contains('\\') && !s.contains("..")
}

/// Parses `title:"..."` from an Antigravity `.pbtxt` annotation file.
/// Handles raw UTF-8 as well as protobuf text-format escapes (`\"`, `\\`, `\n`, `\r`, `\t`,
/// octal `\NNN`, `\xHH`, `\uHHHH`, `\UHHHHHHHH`).
pub fn parse_agy_annotation_title(content: &str) -> Option<String> {
    let bytes = content.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // Match field identifier `title` at a word boundary.
        if bytes[i..].starts_with(b"title") {
            let prev_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let mut j = i + 5;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if prev_ok && j < bytes.len() && bytes[j] == b':' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'"' {
                    let parsed = parse_pbtxt_quoted_string(&bytes[j + 1..])?;
                    return clean_title(&parsed);
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_pbtxt_quoted_string(bytes: &[u8]) -> Option<String> {
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len().min(128));
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return String::from_utf8(out).ok();
        }
        if b == b'\\' {
            i += 1;
            if i >= bytes.len() {
                return None;
            }
            match bytes[i] {
                b'"' => {
                    out.push(b'"');
                    i += 1;
                }
                b'\\' => {
                    out.push(b'\\');
                    i += 1;
                }
                b'n' => {
                    out.push(b'\n');
                    i += 1;
                }
                b'r' => {
                    out.push(b'\r');
                    i += 1;
                }
                b't' => {
                    out.push(b'\t');
                    i += 1;
                }
                b'0'..=b'7' => {
                    let mut val: u16 = 0;
                    let mut digits = 0;
                    while i < bytes.len() && digits < 3 && (b'0'..=b'7').contains(&bytes[i]) {
                        val = val * 8 + (bytes[i] - b'0') as u16;
                        i += 1;
                        digits += 1;
                    }
                    out.push((val & 0xff) as u8);
                }
                b'x' => {
                    i += 1;
                    if i + 2 <= bytes.len() {
                        if let Ok(s) = std::str::from_utf8(&bytes[i..i + 2]) {
                            if let Ok(val) = u8::from_str_radix(s, 16) {
                                out.push(val);
                                i += 2;
                                continue;
                            }
                        }
                    }
                    return None;
                }
                b'u' => {
                    i += 1;
                    if i + 4 <= bytes.len() {
                        if let Ok(s) = std::str::from_utf8(&bytes[i..i + 4]) {
                            if let Ok(code) = u32::from_str_radix(s, 16) {
                                if let Some(ch) = char::from_u32(code) {
                                    let mut buf = [0u8; 4];
                                    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                                    i += 4;
                                    continue;
                                }
                            }
                        }
                    }
                    return None;
                }
                b'U' => {
                    i += 1;
                    if i + 8 <= bytes.len() {
                        if let Ok(s) = std::str::from_utf8(&bytes[i..i + 8]) {
                            if let Ok(code) = u32::from_str_radix(s, 16) {
                                if let Some(ch) = char::from_u32(code) {
                                    let mut buf = [0u8; 4];
                                    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                                    i += 8;
                                    continue;
                                }
                            }
                        }
                    }
                    return None;
                }
                other => {
                    out.push(other);
                    i += 1;
                }
            }
        } else {
            out.push(b);
            i += 1;
        }
    }
    None
}

#[derive(Deserialize)]
struct CodexIndexLine {
    id: String,
    thread_name: String,
}

/// Parses Codex `session_index.jsonl`, keeping the latest `thread_name` per `id`
/// so in-agent renames win over earlier titles.
pub fn parse_codex_session_index(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<CodexIndexLine>(trimmed) {
            if let Some(title) = clean_title(&entry.thread_name) {
                map.insert(entry.id, title);
            }
        }
    }
    map
}

#[derive(Deserialize)]
struct AgyHistoryLine {
    #[serde(rename = "conversationId")]
    conversation_id: Option<String>,
    workspace: Option<String>,
    timestamp: Option<u64>,
}

#[derive(Deserialize)]
struct CodexRolloutLine {
    #[serde(rename = "type")]
    line_type: Option<String>,
    payload: Option<CodexRolloutMetaPayload>,
}

#[derive(Deserialize)]
struct CodexRolloutMetaPayload {
    id: Option<String>,
    session_id: Option<String>,
    cwd: Option<String>,
}

type CacheStamp = (Option<SystemTime>, u64);

pub struct AgentMetadataStore {
    agy_annotations_dir: PathBuf,
    agy_history_path: PathBuf,
    codex_session_index_path: PathBuf,
    codex_sessions_dir: PathBuf,
    agy_cache: HashMap<String, (CacheStamp, Option<String>)>,
    codex_index_cache: Option<(CacheStamp, HashMap<String, String>)>,
}

impl Default for AgentMetadataStore {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentMetadataStore {
    pub fn new() -> Self {
        Self::with_paths(
            default_agy_annotations_dir(),
            default_agy_history_path(),
            default_codex_session_index_path(),
            default_codex_sessions_dir(),
        )
    }

    pub fn with_paths(
        agy_annotations_dir: PathBuf,
        agy_history_path: PathBuf,
        codex_session_index_path: PathBuf,
        codex_sessions_dir: PathBuf,
    ) -> Self {
        Self {
            agy_annotations_dir,
            agy_history_path,
            codex_session_index_path,
            codex_sessions_dir,
            agy_cache: HashMap::new(),
            codex_index_cache: None,
        }
    }

    /// Resolves the authoritative Agent Session Title for `(agent_id, session_id)`.
    /// Results are stat-cached by `(mtime, len)` so polling incurs minimal I/O.
    pub fn resolve_session_title(&mut self, agent_id: &str, session_id: &str) -> Option<String> {
        if !is_safe_session_id(session_id) {
            return None;
        }
        match agent_id {
            "agy" => self.resolve_agy_title(session_id),
            "codex" => self.resolve_codex_title(session_id),
            _ => None,
        }
    }

    fn resolve_agy_title(&mut self, conversation_id: &str) -> Option<String> {
        let path = self
            .agy_annotations_dir
            .join(format!("{conversation_id}.pbtxt"));
        let Ok(meta) = std::fs::metadata(&path) else {
            return None;
        };
        let stamp = (meta.modified().ok(), meta.len());
        if let Some((cached_stamp, cached_title)) = self.agy_cache.get(conversation_id) {
            if *cached_stamp == stamp {
                return cached_title.clone();
            }
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            return None;
        };
        let title = parse_agy_annotation_title(&content);
        self.agy_cache
            .insert(conversation_id.to_string(), (stamp, title.clone()));
        title
    }

    fn resolve_codex_title(&mut self, thread_id: &str) -> Option<String> {
        let Ok(meta) = std::fs::metadata(&self.codex_session_index_path) else {
            return None;
        };
        let stamp = (meta.modified().ok(), meta.len());
        let needs_reload = self
            .codex_index_cache
            .as_ref()
            .is_none_or(|(cached_stamp, _)| *cached_stamp != stamp);
        if needs_reload {
            let Ok(content) = std::fs::read_to_string(&self.codex_session_index_path) else {
                return None;
            };
            let parsed = parse_codex_session_index(&content);
            self.codex_index_cache = Some((stamp, parsed));
        }
        self.codex_index_cache
            .as_ref()
            .and_then(|(_, map)| map.get(thread_id).cloned())
    }

    /// Zero-hook fallback: discovers the most recent `agy` conversation in `cwd` started
    /// at or after `started_at - 2s`, excluding IDs already bound to other panes.
    /// Callers must only invoke this when a single unbound active `agy` pane exists in `cwd`.
    pub fn discover_agy_session_for_cwd(
        &self,
        cwd: &Path,
        started_at: SystemTime,
        claimed_ids: &HashSet<&str>,
    ) -> Option<String> {
        let tail = read_file_tail(&self.agy_history_path, HISTORY_TAIL_BYTES)?;
        let target_cwd = normalize_dir_key(&cwd.to_string_lossy());
        let min_ts_ms = started_at
            .checked_sub(Duration::from_secs(DISCOVERY_GRACE_SECS))
            .unwrap_or(UNIX_EPOCH)
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        for line in tail.lines().rev() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(entry) = serde_json::from_str::<AgyHistoryLine>(trimmed) else {
                continue;
            };
            let Some(ts) = entry.timestamp else {
                continue;
            };
            if ts < min_ts_ms {
                continue;
            }
            let Some(ws) = entry.workspace.as_deref() else {
                continue;
            };
            if normalize_dir_key(ws) != target_cwd {
                continue;
            }
            let Some(cid) = entry.conversation_id.filter(|s| is_safe_session_id(s)) else {
                continue;
            };
            if !claimed_ids.contains(cid.as_str()) {
                return Some(cid);
            }
        }
        None
    }

    /// Zero-hook fallback: discovers the most recent Codex rollout session matching `cwd`
    /// modified at or after `started_at - 2s`, excluding IDs already bound to other panes.
    /// Callers must only invoke this when a single unbound active Codex pane exists in `cwd`.
    pub fn discover_codex_session_for_cwd(
        &self,
        cwd: &Path,
        started_at: SystemTime,
        claimed_ids: &HashSet<&str>,
    ) -> Option<String> {
        if !self.codex_sessions_dir.is_dir() {
            return None;
        }
        let target_cwd = normalize_dir_key(&cwd.to_string_lossy());
        let min_time = started_at
            .checked_sub(Duration::from_secs(DISCOVERY_GRACE_SECS))
            .unwrap_or(UNIX_EPOCH);

        let mut candidates = Vec::new();
        collect_recent_jsonl_files(&self.codex_sessions_dir, 0, min_time, &mut candidates);
        candidates.sort_by_key(|b| std::cmp::Reverse(b.0));
        candidates.truncate(MAX_CODEX_ROLLOUT_CANDIDATES);

        for (_mtime, path) in candidates {
            let Some(first_line) = read_first_line(&path) else {
                continue;
            };
            let Ok(meta) = serde_json::from_str::<CodexRolloutLine>(&first_line) else {
                continue;
            };
            if meta.line_type.as_deref() != Some("session_meta") {
                continue;
            }
            let Some(payload) = meta.payload else {
                continue;
            };
            let Some(rollout_cwd) = payload.cwd.as_deref() else {
                continue;
            };
            if normalize_dir_key(rollout_cwd) != target_cwd {
                continue;
            }
            let Some(id) = payload
                .id
                .or(payload.session_id)
                .filter(|s| is_safe_session_id(s))
            else {
                continue;
            };
            if !claimed_ids.contains(id.as_str()) {
                return Some(id);
            }
        }
        None
    }
}

fn read_file_tail(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    // Skip a potentially truncated first line when seeking into the middle of the file.
    let slice = if start > 0 {
        buf.iter()
            .position(|&b| b == b'\n')
            .map(|idx| &buf[idx + 1..])
            .unwrap_or(&buf)
    } else {
        &buf
    };
    Some(String::from_utf8_lossy(slice).into_owned())
}

fn read_first_line(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 4096];
    let n = file.read(&mut buf).ok()?;
    if n == 0 {
        return None;
    }
    let slice = buf[..n]
        .iter()
        .position(|&b| b == b'\n')
        .map(|idx| &buf[..idx])
        .unwrap_or(&buf[..n]);
    Some(String::from_utf8_lossy(slice).into_owned())
}

fn collect_recent_jsonl_files(
    dir: &Path,
    depth: usize,
    min_time: SystemTime,
    out: &mut Vec<(SystemTime, PathBuf)>,
) {
    if depth > 4 {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            subdirs.push((name, path));
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            if let Ok(meta) = entry.metadata() {
                if let Ok(modified) = meta.modified() {
                    if modified >= min_time {
                        out.push((modified, path));
                    }
                }
            }
        }
    }
    // Sort date directories descending (e.g. `2026/12/30`) and visit newest first.
    subdirs.sort_by_key(|b| std::cmp::Reverse(b.0.clone()));
    for (_name, sub) in subdirs {
        collect_recent_jsonl_files(&sub, depth + 1, min_time, out);
        if out.len() >= MAX_CODEX_ROLLOUT_CANDIDATES * 2 {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn parse_agy_annotation_title_handles_utf8_and_escapes() {
        assert_eq!(
            parse_agy_annotation_title(
                r#"title:"Debug aeterm terminal copy issue"  last_user_view_time:{seconds:1}"#
            ),
            Some("Debug aeterm terminal copy issue".into())
        );
        assert_eq!(
            parse_agy_annotation_title("title:\"实现登录流程\"  marked_as_unread:false"),
            Some("实现登录流程".into())
        );
        assert_eq!(
            parse_agy_annotation_title(r#"title:"Fix \"quote\" \\ path\tnow""#),
            Some(r#"Fix "quote" \ path now"#.into())
        );
        // Protobuf octal-escaped UTF-8 bytes for "中" (E4 B8 AD)
        assert_eq!(
            parse_agy_annotation_title(r#"title:"\344\270\255\346\226\207""#),
            Some("中文".into())
        );
        assert_eq!(
            parse_agy_annotation_title(r#"last_user_view_time:{seconds:1} subtitle:"nope""#),
            None
        );
        assert_eq!(parse_agy_annotation_title(r#"title:"   ""#), None);
    }

    #[test]
    fn parse_codex_session_index_uses_latest_thread_name() {
        let content = concat!(
            r#"{"id":"t1","thread_name":"Initial title","updated_at":"2026-12-16T01:00:00Z"}"#,
            "\n",
            r#"invalid json line"#,
            "\n",
            r#"{"id":"t2","thread_name":"介绍 no-prose skill","updated_at":"2026-12-16T02:00:00Z"}"#,
            "\n",
            r#"{"id":"t1","thread_name":"Renamed session","updated_at":"2026-12-16T03:00:00Z"}"#,
            "\n"
        );
        let map = parse_codex_session_index(content);
        assert_eq!(map.get("t1").map(String::as_str), Some("Renamed session"));
        assert_eq!(map.get("t2").map(String::as_str), Some("介绍 no-prose skill"));
    }

    #[test]
    fn resolve_and_discover_agy_and_codex_sessions_isolated() {
        let root = std::env::temp_dir().join(format!("aeterm-meta-{}", Uuid::new_v4()));
        let agy_ann = root.join("agy-annotations");
        let agy_hist = root.join("history.jsonl");
        let codex_idx = root.join("session_index.jsonl");
        let codex_sessions = root.join("sessions").join("2026").join("12").join("30");
        std::fs::create_dir_all(&agy_ann).expect("mkdir agy_ann");
        std::fs::create_dir_all(&codex_sessions).expect("mkdir codex_sessions");

        let now = SystemTime::now();
        let now_ms = now
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        std::fs::write(
            agy_ann.join("conv-1.pbtxt"),
            "title:\"Initial agy title\"",
        )
        .expect("write agy pbtxt");
        std::fs::write(
            &agy_hist,
            format!(
                "{{\"conversationId\":\"conv-claimed\",\"workspace\":\"C:\\\\Projects\\\\aeterm\",\"timestamp\":{now_ms}}}\n{{\"conversationId\":\"conv-1\",\"workspace\":\"c:/projects/aeterm/\",\"timestamp\":{now_ms}}}\n"
            ),
        )
        .expect("write agy history");

        std::fs::write(
            &codex_idx,
            r#"{"id":"thr-1","thread_name":"Codex first title"}"#,
        )
        .expect("write codex index");
        std::fs::write(
            codex_sessions.join("rollout-2026-12-30-thr-1.jsonl"),
            "{\"timestamp\":\"2026-12-30T10:00:00Z\",\"type\":\"session_meta\",\"payload\":{\"id\":\"thr-1\",\"cwd\":\"\\\\\\\\?\\\\C:\\\\Projects\\\\aeterm\"}}\n",
        )
        .expect("write codex rollout");

        let mut store = AgentMetadataStore::with_paths(
            agy_ann.clone(),
            agy_hist,
            codex_idx.clone(),
            root.join("sessions"),
        );

        assert_eq!(
            store.resolve_session_title("agy", "conv-1"),
            Some("Initial agy title".into())
        );
        // Path traversal rejected
        assert_eq!(store.resolve_session_title("agy", "../conv-1"), None);
        assert_eq!(
            store.resolve_session_title("codex", "thr-1"),
            Some("Codex first title".into())
        );

        let cwd = Path::new(r"C:\Projects\aeterm");
        let mut claimed = HashSet::new();
        assert_eq!(
            store.discover_agy_session_for_cwd(cwd, now, &claimed),
            Some("conv-1".into())
        );
        claimed.insert("conv-1");
        assert_eq!(
            store.discover_agy_session_for_cwd(cwd, now, &claimed),
            Some("conv-claimed".into())
        );

        let empty_claimed = HashSet::new();
        assert_eq!(
            store.discover_codex_session_for_cwd(cwd, now, &empty_claimed),
            Some("thr-1".into())
        );
        let mut claimed_codex = HashSet::new();
        claimed_codex.insert("thr-1");
        assert_eq!(
            store.discover_codex_session_for_cwd(cwd, now, &claimed_codex),
            None
        );

        // Codex index rename refreshes cleanly when file changes.
        std::fs::write(
            &codex_idx,
            "{\"id\":\"thr-1\",\"thread_name\":\"Codex first title\"}\n{\"id\":\"thr-1\",\"thread_name\":\"Codex renamed title with extra length\"}\n",
        )
        .expect("update codex index");
        assert_eq!(
            store.resolve_session_title("codex", "thr-1"),
            Some("Codex renamed title with extra length".into())
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
